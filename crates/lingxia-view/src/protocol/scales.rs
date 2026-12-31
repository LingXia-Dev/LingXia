//! Theme steps on the wire: `[slot, times, plus]` resolved against the page's scales.
use super::{FIELDS, Record, SCALES, field, values};
use crate::text::theme_fonts::{Face, Faces};
use lingxia_theme::Font;
use serde_json::Value;
use std::sync::{Arc, LazyLock};

/// One slot's value: a length or duration, an easing's control points, or none (`em`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Slot {
    Number(f64),
    Easing([f64; 4]),
    None,
}

/// The scale values a page resolves its steps against, one per slot in wire order.
#[derive(Clone, Debug, PartialEq)]
pub struct Scales {
    pub revision: u64,
    slots: Vec<Slot>,
    /// The pack's faces for `sans`, `serif` and `mono`.
    faces: Faces,
}

/// The step a resolved field came from, kept to resolve it again when the scales change.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Number {
        slot: usize,
        times: f64,
        plus: f64,
    },
    /// A transition as encoded, with its motion steps.
    Transition(Value),
    /// A slider part as encoded, with its number steps.
    Part(Value),
    /// A slider part inside the state style `state`, as encoded.
    StatePart {
        state: usize,
        part: Value,
    },
}

static BUILTIN: LazyLock<Arc<Scales>> = LazyLock::new(|| {
    Arc::new(
        Scales::from_pack(&lingxia_theme::default_pack(), &Default::default(), 0)
            .expect("default pack scales"),
    )
});

/// A CSS timing function as cubic-bezier control points.
fn easing(css: &str) -> Option<[f64; 4]> {
    Some(match css {
        "linear" => [0.0, 0.0, 1.0, 1.0],
        "ease" => [0.25, 0.1, 0.25, 1.0],
        "ease-in" => [0.42, 0.0, 1.0, 1.0],
        "ease-out" => [0.0, 0.0, 0.58, 1.0],
        "ease-in-out" => [0.42, 0.0, 0.58, 1.0],
        _ => {
            let points: Vec<f64> = css
                .strip_prefix("cubic-bezier(")?
                .strip_suffix(')')?
                .split(',')
                .map(|p| p.trim().parse().ok())
                .collect::<Option<_>>()?;
            points.try_into().ok()?
        }
    })
}

/// The faces of a `scales` push by name, without where a file lies; `None` when all three are the
/// platform's.
pub(crate) fn font_names(pushed: &Value) -> Option<Value> {
    let name = |face: &Value| -> Value {
        match face {
            Value::String(file) => file.rsplit(['/', '\\']).next().unwrap_or_default().into(),
            other => other.clone(),
        }
    };
    let faces = pushed["families"].as_array()?;
    let names: Vec<Value> = (faces.iter())
        .map(|face| match face {
            Value::Array(files) => files.iter().map(name).collect(),
            other => other.clone(),
        })
        .collect();
    (!names.iter().all(Value::is_null)).then(|| names.into())
}

impl Scales {
    /// The built-in pack's values, for a page whose host pushed none.
    pub fn builtin() -> Arc<Scales> {
        BUILTIN.clone()
    }

    /// The values `pack` gives each slot, and its text drawn in `fonts`. The fonts `pack` itself
    /// names are not looked at: they are no files of this device.
    pub fn from_pack(
        pack: &lingxia_theme::Pack,
        fonts: &lingxia_theme::Fonts<std::path::PathBuf>,
        revision: u64,
    ) -> Result<Scales, String> {
        let mut faces = pack
            .typography
            .family
            .declared()
            .map(|name| name.map(|name| Face::Declared(name.into())));
        for (face, font) in faces.iter_mut().zip(fonts.slots()) {
            match font {
                None => {}
                Some(Font::System) => *face = None,
                Some(Font::Files(files)) => {
                    *face = Some(Face::Files(
                        files
                            .iter()
                            .map(|file| file.to_string_lossy().into())
                            .collect(),
                    ));
                }
            }
        }
        let pack = serde_json::to_value(lingxia_theme::complete(pack.clone()))
            .map_err(|e| e.to_string())?;
        let slots = SCALES
            .iter()
            .map(|(name, family, pointer)| {
                let value = (!pointer.is_empty())
                    .then(|| pack.pointer(pointer))
                    .flatten();
                let missing = || format!("VIEW_ENVIRONMENT: the theme has no {name}");
                Ok(match (*family, value) {
                    ("em", _) => Slot::None,
                    ("ease", Some(Value::String(css))) => {
                        Slot::Easing(easing(css).ok_or_else(missing)?)
                    }
                    (_, Some(value)) => Slot::Number(
                        value
                            .as_f64()
                            .filter(|v| v.is_finite())
                            .ok_or_else(missing)?,
                    ),
                    (_, None) => return Err(missing()),
                })
            })
            .collect::<Result<_, String>>()?;
        Ok(Scales {
            revision,
            slots,
            faces,
        })
    }

    /// As the host pushes it in the environment's `scales` key.
    pub fn push(&self) -> Value {
        let values: Vec<Value> = self
            .slots
            .iter()
            .map(|slot| match slot {
                Slot::Number(value) => (*value).into(),
                Slot::Easing(points) => points.iter().copied().collect(),
                Slot::None => Value::Null,
            })
            .collect();
        let faces: Vec<Value> = self
            .faces
            .iter()
            .map(|face| match face {
                None => Value::Null,
                Some(Face::Declared(name)) => (&**name).into(),
                Some(Face::Files(files)) => files.iter().map(|file| &**file).collect(),
            })
            .collect();
        serde_json::json!({ "revision": self.revision, "values": values, "families": faces })
    }

    /// The host's `scales` push: `{revision, values, families}`, one value per slot and the
    /// `sans`, `serif` and `mono` faces: a declared family, a list of files, or `null` for the
    /// platform's.
    pub fn decode(pushed: &Value) -> Result<Scales, String> {
        let invalid = || "VIEW_ENVIRONMENT: invalid scales".to_string();
        let revision = pushed["revision"].as_u64().ok_or_else(invalid)?;
        let values = pushed["values"]
            .as_array()
            .filter(|values| values.len() == SCALES.len())
            .ok_or_else(invalid)?;
        let slots = SCALES
            .iter()
            .zip(values)
            .map(|((_, family, _), value)| match (*family, value) {
                ("em", Value::Null) => Some(Slot::None),
                ("ease", Value::Array(points)) if points.len() == 4 => {
                    let points: Vec<f64> = points
                        .iter()
                        .map(|p| p.as_f64().filter(|p| p.is_finite()))
                        .collect::<Option<_>>()?;
                    ((0.0..=1.0).contains(&points[0]) && (0.0..=1.0).contains(&points[2]))
                        .then(|| Slot::Easing([points[0], points[1], points[2], points[3]]))
                }
                ("em" | "ease", _) => None,
                (_, value) => value
                    .as_f64()
                    .filter(|v| v.is_finite() && (0.0..=16384.0).contains(v))
                    .map(Slot::Number),
            })
            .collect::<Option<_>>()
            .ok_or_else(invalid)?;
        let faces = pushed["families"]
            .as_array()
            .filter(|families| families.len() == 3)
            .and_then(|families| {
                let mut out = Faces::default();
                for (slot, family) in out.iter_mut().zip(families) {
                    *slot = match family {
                        Value::Null => None,
                        Value::String(name)
                            if (1..=64).contains(&name.len()) && !name.contains(',') =>
                        {
                            Some(Face::Declared(name.as_str().into()))
                        }
                        Value::Array(files) if !files.is_empty() => {
                            let files = files.iter().map(|file| file.as_str().map(Arc::from));
                            Some(Face::Files(files.collect::<Option<_>>()?))
                        }
                        _ => return None,
                    };
                }
                Some(out)
            })
            .ok_or_else(invalid)?;
        Ok(Scales {
            revision,
            slots,
            faces,
        })
    }

    /// The pack's faces for `sans`, `serif` and `mono`.
    pub fn faces(&self) -> &Faces {
        &self.faces
    }

    /// The small control radius rings around text take.
    pub fn control_radius(&self) -> f32 {
        self.named("radius.sm").unwrap_or(4.0) as f32
    }

    /// The value of the slot named `name` (`radius.sm`).
    pub fn named(&self, name: &str) -> Option<f64> {
        self.number(SCALES.iter().position(|(slot, ..)| *slot == name)?)
    }

    fn number(&self, slot: usize) -> Option<f64> {
        match self.slots.get(slot) {
            Some(Slot::Number(value)) => Some(*value),
            _ => None,
        }
    }
}

/// `value` of field `id` with its steps resolved, and the step it came from; `None` when it
/// holds none. An `em` step stays for layout, which knows the node's font size.
pub(crate) fn resolve(
    tag: usize,
    id: usize,
    value: &Value,
    scales: &Scales,
) -> Result<Option<(Value, Step)>, String> {
    if super::PARTS.contains(&id) {
        if !value.is_array() {
            return Ok(None);
        }
        return Ok(part(tag, value, scales)?.map(|resolved| (resolved, Step::Part(value.clone()))));
    }
    if id == field::TRANSITION {
        if !value.is_object() {
            return Ok(None);
        }
        return Ok(
            transition(value, scales)?.map(|resolved| (resolved, Step::Transition(value.clone())))
        );
    }
    let Some(step) = value.as_array() else {
        return Ok(None);
    };
    let (slot, times, plus) = values::scale_step(id, step)?;
    if SCALES[slot].1 == "em" {
        return Ok(None);
    }
    let step = Step::Number { slot, times, plus };
    Ok(Some((number(tag, id, &step, scales)?, step)))
}

fn number(tag: usize, id: usize, step: &Step, scales: &Scales) -> Result<Value, String> {
    let Step::Number { slot, times, plus } = *step else {
        unreachable!("a number step");
    };
    let base = scales
        .number(slot)
        .ok_or_else(|| format!("VIEW_SCALE: no value for {}", SCALES[slot].0))?;
    let resolved = times * base + plus;
    let signed = id == field::LETTER_SPACING || matches!(FIELDS[id].1, "margin" | "inset");
    if !signed && resolved < 0.0 {
        return Err(format!("VIEW_STYLE: {} resolves below 0", FIELDS[id].0));
    }
    let resolved = serde_json::Number::from_f64(resolved)
        .map(Value::Number)
        .ok_or("VIEW_STYLE: invalid length")?;
    values::check(tag, id, &resolved)?;
    Ok(resolved)
}

/// A slider part's `[field, value, …]` with its number steps replaced by their values; `None`
/// when it has none. The part has no box, so an `em` step keeps the built-in value it decodes to.
fn part(tag: usize, encoded: &Value, scales: &Scales) -> Result<Option<Value>, String> {
    let raw = encoded
        .as_array()
        .ok_or("VIEW_STYLE: invalid slider part")?;
    let mut pairs = raw.clone();
    let mut changed = false;
    for pair in pairs.as_chunks_mut::<2>().0 {
        let (Some(id), Some(step)) = (values::index(&pair[0]), pair[1].as_array()) else {
            continue;
        };
        if !super::SCALE_STEP_FIELDS.contains(&id) {
            continue;
        }
        let (slot, times, plus) = values::scale_step(id, step)?;
        if SCALES[slot].1 == "em" {
            continue;
        }
        pair[1] = number(tag, id, &Step::Number { slot, times, plus }, scales)?;
        changed = true;
    }
    Ok(changed.then_some(Value::Array(pairs)))
}

/// The slider parts of state styles with their number steps replaced by their values, each
/// with the step that resolves it again.
pub(crate) fn resolve_states(
    tag: usize,
    states: &mut [super::values::StateStyle],
    scales: &Scales,
) -> Result<Vec<(usize, Step)>, String> {
    let mut steps = Vec::new();
    for (state, fields) in states {
        for (id, value) in fields.iter_mut() {
            if !super::PARTS.contains(id) {
                continue;
            }
            if let Some(resolved) = part(tag, value, scales)? {
                let encoded = std::mem::replace(value, resolved);
                steps.push((
                    *id,
                    Step::StatePart {
                        state: *state,
                        part: encoded,
                    },
                ));
            }
        }
    }
    Ok(steps)
}

/// A transition with its motion steps replaced by their values; `None` when it has none.
fn transition(encoded: &Value, scales: &Scales) -> Result<Option<Value>, String> {
    let object = encoded
        .as_object()
        .ok_or("VIEW_TRANSITION: invalid transition")?;
    let slot = |value: Option<&Value>| match value.and_then(Value::as_array).map(Vec::as_slice) {
        Some([slot, _, _]) => values::index(slot),
        _ => None,
    };
    let duration_slot = slot(object.get("durationMs"));
    let easing_slot = slot(object.get("easing"));
    if duration_slot.is_none() && easing_slot.is_none() {
        return Ok(None);
    }
    let mut value = encoded.clone();
    if let Some(slot) = duration_slot {
        let ms = scales
            .number(slot)
            .ok_or("VIEW_TRANSITION: invalid transition")?;
        value["durationMs"] = ms.into();
    }
    if let Some(slot) = easing_slot {
        let Some(Slot::Easing(points)) = scales.slots.get(slot) else {
            return Err("VIEW_TRANSITION: invalid transition".into());
        };
        value["easing"] = points.iter().copied().collect();
    }
    Ok(Some(value))
}

/// `records` resolved again under `scales`; `None` when none holds a step.
pub(crate) fn rescale(
    records: &[Record],
    scales: &Scales,
) -> Result<Option<Arc<[Record]>>, String> {
    if records
        .iter()
        .all(|record| record.fields.steps().is_empty())
    {
        return Ok(None);
    }
    let mut rescaled = records.to_vec();
    for record in &mut rescaled {
        let steps = record.fields.steps().to_vec();
        if steps.is_empty() {
            continue;
        }
        let tag = record.tag;
        for (id, step) in steps {
            let value = match &step {
                Step::Number { .. } => number(tag, id, &step, scales)?,
                Step::Transition(encoded) => {
                    transition(encoded, scales)?.unwrap_or_else(|| encoded.clone())
                }
                Step::Part(encoded) => {
                    part(tag, encoded, scales)?.unwrap_or_else(|| encoded.clone())
                }
                Step::StatePart {
                    state,
                    part: encoded,
                } => {
                    let value = part(tag, encoded, scales)?.unwrap_or_else(|| encoded.clone());
                    record.fields.set_state(*state, id, value);
                    continue;
                }
            };
            record.fields.set(id, value);
        }
    }
    Ok(Some(rescaled.into()))
}

/// An `em` step on field `id` of `record`: its times and plus, resolved at layout.
pub(crate) fn em(record: &Record, id: usize) -> Option<(f32, f32)> {
    let value = record.get(id)?;
    match value.as_array()?.as_slice() {
        [slot, times, plus] if SCALES.get(values::index(slot)?)?.1 == "em" => {
            Some((times.as_f64()? as f32, plus.as_f64()? as f32))
        }
        _ => None,
    }
}
