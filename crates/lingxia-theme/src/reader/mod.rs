//! Read a theme file or the changes a person made to the product's theme.

pub mod build;
mod edit;
pub mod file;
pub mod json;
mod repair;
pub use edit::{Keep, with_color};
pub use repair::{Moved, Repair, repair};

#[cfg(test)]
mod tests;

use crate::{Pack, Role};
use file::{Fault, LOOKS, Owner, Theme};
use json::{Entry, Json, Node};
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Debug, Serialize)]
pub struct Problem {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub setting: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub color: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub against: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub look: Option<&'static str>,
    pub reason: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suggested: Option<String>,
    pub message: String,
}

#[derive(Debug, Serialize)]
pub struct Warning {
    pub color: &'static str,
    pub against: &'static str,
    pub look: &'static str,
    pub reason: &'static str,
    pub message: String,
}

#[derive(Debug, Default, Serialize)]
pub struct Check {
    pub colors: BTreeMap<&'static str, BTreeMap<String, String>>,
    pub settings: Value,
    pub changed: BTreeMap<&'static str, Vec<String>>,
    pub problems: Vec<Problem>,
    pub warnings: Vec<Warning>,
}

fn settings(pack: &Pack) -> Value {
    let text = &pack.typography;
    let sizes: BTreeMap<_, _> = file::TEXT_STEPS
        .into_iter()
        .map(|step| (step, format!("{}/{}", text.scale[step], text.leading[step])))
        .collect();
    let corners: BTreeMap<_, _> = file::RADIUS_STEPS
        .into_iter()
        .map(|step| (step, pack.shape.radius[step]))
        .collect();
    let motion = &pack.motion;
    // Which files they are is nothing an lxapp learns.
    let fonts: BTreeMap<_, _> = file::SLOTS
        .into_iter()
        .zip(pack.font.slots())
        .map(|(slot, font)| match font {
            Some(crate::Font::Files(_)) => (slot, "product"),
            _ => (slot, crate::SYSTEM_FAMILY),
        })
        .collect();
    serde_json::json!({
        "font": fonts, "text-size": sizes, "radius": corners,
        "glass": pack.glass.unwrap_or(crate::GlassMode::Auto), "spacing": pack.space.unit,
        "duration": {"fast": motion.fast, "base": motion.base, "slow": motion.slow},
        "ease": {"standard": motion.easing, "enter": motion.enter, "exit": motion.exit}
    })
}

impl Check {
    pub fn product(looks: &crate::ThemeLooks) -> Self {
        let mut check = Self {
            settings: settings(looks.pack()),
            ..Self::default()
        };
        for dark in [false, true] {
            check.preview(
                usize::from(dark),
                looks.palette(dark, false),
                looks.app_colors(dark, false),
            );
        }
        check
    }

    fn preview(
        &mut self,
        look: usize,
        palette: &[crate::Rgba],
        app: &BTreeMap<String, crate::Rgba>,
    ) {
        let mut colors: BTreeMap<_, _> = Role::ALL
            .into_iter()
            .map(|role| (role.name().to_owned(), palette[role as usize].hex()))
            .collect();
        colors.extend(app.iter().map(|(key, color)| (key.clone(), color.hex())));
        self.changed.entry(LOOKS[look]).or_default();
        self.colors.insert(LOOKS[look], colors);
        for status in [Role::Danger, Role::Success, Role::Warning] {
            if crate::distance(palette[Role::Accent as usize], palette[status as usize])
                < crate::ALIKE
            {
                let advice = crate::Advice {
                    appearance: build::APPEARANCES[look],
                    hint: crate::Hint::Alike {
                        status,
                        other: Role::Accent,
                    },
                };
                self.warnings.push(Warning {
                    color: "accent",
                    against: status.name(),
                    look: LOOKS[look],
                    reason: "alike",
                    message: advice.to_string(),
                });
            }
        }
    }

    pub fn result(&self) -> Result<(), String> {
        if self.problems.is_empty() {
            return Ok(());
        }
        let mut lines: Vec<_> = self
            .problems
            .iter()
            .map(|problem| problem.message.as_str())
            .collect();
        lines.dedup();
        Err(lines.join("\n"))
    }
}

// An object's source positions identify fields for a picker instead of lines in a file.
#[derive(Clone, Default)]
enum Field {
    #[default]
    Root,
    Colors,
    Color(String, usize),
    Setting(String),
}

impl Field {
    fn child(&self, key: &str) -> Self {
        match self {
            Self::Root if key == "colors" => Self::Colors,
            Self::Root if key == "accent" => Self::Color(key.into(), 0),
            Self::Root => Self::Setting(key.into()),
            Self::Colors if key == "*" => Self::Setting("colors.*".into()),
            Self::Colors => Self::Color(key.into(), 0),
            Self::Color(name, look) => Self::Color(
                name.clone(),
                LOOKS.iter().position(|v| *v == key).unwrap_or(*look),
            ),
            Self::Setting(path) => Self::Setting(format!("{path}.{key}")),
        }
    }

    fn item(&self, index: usize) -> Self {
        match self {
            Self::Color(name, look) if matches!(name.as_str(), "chart" | "hue") => {
                Self::Color(format!("{name}-{}", index + 1), *look)
            }
            _ => self.clone(),
        }
    }
}

fn node(value: &Value, field: Field, fields: &mut Vec<Field>) -> Node {
    let line = fields.len();
    fields.push(field.clone());
    let value = match value {
        Value::Null => Json::Word("null"),
        Value::Bool(true) => Json::Word("true"),
        Value::Bool(false) => Json::Word("false"),
        Value::Number(number) => Json::Number(number.as_f64().unwrap_or(f64::NAN)),
        Value::String(text) => Json::Text(text.clone()),
        Value::Array(items) => Json::List(
            items
                .iter()
                .enumerate()
                .map(|(i, item)| node(item, field.item(i), fields))
                .collect(),
        ),
        Value::Object(entries) => Json::Object(
            entries
                .iter()
                .map(|(key, value)| {
                    let node = node(value, field.child(key), fields);
                    Entry {
                        key: key.clone(),
                        line: node.line,
                        node,
                    }
                })
                .collect(),
        ),
    };
    Node { line, value }
}

pub const MAX_BYTES: usize = 64 * 1024;

pub fn prune(value: &mut Value) {
    let empty = |v: &Value| v.as_object().is_some_and(serde_json::Map::is_empty);
    if let Some(map) = value.as_object_mut() {
        if let Some(colors) = map.get_mut("colors").and_then(Value::as_object_mut) {
            colors.retain(|name, v| name == "*" || !empty(v));
        }
        map.retain(|key, v| {
            !matches!(
                key.as_str(),
                "accent" | "colors" | "font" | "text-size" | "radius" | "duration" | "ease"
            ) || !empty(v)
        });
    }
}

/// Takes out of a preference's `font` what is not `"system"`, with one fault each.
fn only_system(font: &mut Node, faults: &mut Vec<Fault>) {
    let mut refuse = |line, what: &str| {
        faults.push(Fault {
            at: file::At { file: 0, line },
            text: format!(
                "{what} in a theme preference can only be \"{}\"; font files are the product's to choose",
                crate::SYSTEM_FAMILY
            ),
        });
    };
    let Json::Object(slots) = &mut font.value else {
        refuse(font.line, "each of sans, serif and mono under font");
        font.value = Json::Object(Vec::new());
        return;
    };
    slots.retain(|slot| {
        let fits = !file::SLOTS.contains(&&*slot.key)
            || matches!(&slot.node.value, Json::Text(text) if text == crate::SYSTEM_FAMILY);
        if !fits {
            refuse(slot.node.line, &format!("font.{}", slot.key));
        }
        fits
    });
}

fn merged(base: &Theme, value: &Value) -> (Theme, Vec<Field>, Vec<Fault>) {
    if value.to_string().len() > MAX_BYTES {
        let fault = Fault {
            at: file::At::default(),
            text: "a theme is at most 64 KB".into(),
        };
        return (base.clone(), vec![Field::Root], vec![fault]);
    }
    let mut value = value.clone();
    prune(&mut value);
    let mut fields = Vec::new();
    let mut root = node(&value, Field::default(), &mut fields);
    let mut faults = Vec::new();
    if let Json::Object(entries) = &mut root.value {
        entries.retain(|entry| {
            if matches!(entry.key.as_str(), "extends" | "$schema") {
                faults.push(Fault {
                    at: file::At {
                        file: 0,
                        line: entry.line,
                    },
                    text: format!(
                        "leave out {}: a theme preference starts from the product's theme",
                        entry.key
                    ),
                });
                return false;
            }
            true
        });
        for entry in entries.iter_mut().filter(|entry| entry.key == "font") {
            only_system(&mut entry.node, &mut faults);
        }
    }
    let (choice, _) = file::read_file(&root, Owner::Host, 0, &mut faults);
    let mut theme = base.clone();
    theme.take(choice);
    (theme, fields, faults)
}

/// A host file extending the merged, written product theme. The preview reuses the proof's palettes.
pub fn preference(base: &Theme, name: &str, value: &Value) -> (Pack, Check) {
    let (theme, fields, faults) = merged(base, value);
    let mut check = Check::default();
    let (pack, issues) = build::judge(&theme, Owner::Host, name, None, |look| {
        check.preview(build::look_of(look.appearance), &look.palette, &look.app)
    });
    check.settings = settings(&pack);
    check.changed = edit::changed(base, &theme, value);
    let invalid = |fault: Fault| {
        let (setting, color, look) = match fields.get(fault.at.line) {
            Some(Field::Color(name, look)) => (String::new(), name.clone(), Some(LOOKS[*look])),
            Some(Field::Setting(path)) => (path.clone(), String::new(), None),
            Some(Field::Colors) => ("colors".into(), String::new(), None),
            _ => ("$".into(), String::new(), None),
        };
        Problem {
            setting,
            color,
            look,
            against: None,
            reason: "invalid",
            suggested: None,
            message: fault.text,
        }
    };
    check.problems.extend(faults.into_iter().map(invalid));
    for issue in issues {
        if issue.color.is_empty() {
            let mut problem = invalid(issue.fault);
            if let Some(setting) = issue.setting {
                problem = Problem {
                    message: format!("{setting} needs a line height too, such as \"16/24\""),
                    setting,
                    color: String::new(),
                    look: None,
                    ..problem
                };
            }
            check.problems.push(problem);
            continue;
        }
        check.problems.push(Problem {
            setting: String::new(),
            color: issue.color,
            look: Some(LOOKS[issue.look]),
            against: issue.against,
            reason: issue.reason,
            suggested: issue.suggested.map(crate::Rgba::hex),
            message: issue.fault.text,
        });
    }
    (pack, check)
}
