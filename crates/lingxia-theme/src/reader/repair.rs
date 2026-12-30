//! Fit the affected pairs, then prove the whole theme before returning it.

use super::build::color_in as color;
use super::{
    Field, LOOKS, Owner, Theme, build,
    edit::{Keep, at, put, writable},
    file::GROUNDS,
    merged, prune,
};
use crate::{About, ColorUse, ResolvedTheme, Rgba, Role, contrast, over};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, PartialEq, Serialize)]
pub struct Repair {
    pub theme: Value,
    pub moved: Vec<Moved>,
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(untagged)]
pub enum Moved {
    Color { color: String, look: &'static str },
    Setting { setting: String },
}

impl Moved {
    fn order(&self) -> (usize, &str, bool) {
        match self {
            Self::Setting { setting } => (usize::MAX, setting, false),
            Self::Color { color, look } => {
                let rank = GROUNDS
                    .into_iter()
                    .chain(["text", "text-muted", "text-faint", "accent"])
                    .position(|name| name == color.as_str())
                    .unwrap_or(usize::MAX - 1);
                (rank, color, *look == "dark")
            }
        }
    }
}

// Compare the two files, including writes that completed a list or split a single paint.
fn written(value: &Value) -> BTreeMap<Moved, &Value> {
    let mut fields = BTreeMap::new();
    let setting = |setting| Moved::Setting { setting };
    for (name, entry) in value.as_object().into_iter().flatten() {
        if name == "accent" || (name == "colors" && entry.is_object()) {
            continue;
        }
        if matches!(
            name.as_str(),
            "font" | "text-size" | "duration" | "ease" | "radius"
        ) && let Some(steps) = entry.as_object()
        {
            for (step, part) in steps {
                fields.insert(setting(format!("{name}.{step}")), part);
            }
        } else {
            fields.insert(setting(name.clone()), entry);
        }
    }
    let colors = value["colors"].as_object().into_iter().flatten();
    let accent = value.get("accent").map(|entry| ("accent", entry));
    for (name, entry) in colors
        .map(|(name, entry)| (name.as_str(), entry))
        .chain(accent)
    {
        if name == "*" {
            fields.insert(setting("colors.*".into()), entry);
            continue;
        }
        for (slot, look) in LOOKS.into_iter().enumerate() {
            let Some(paint) = at(entry, slot) else {
                continue;
            };
            let place = |color| Moved::Color { color, look };
            if matches!(name, "chart" | "hue") {
                // An empty or overlong list is wrong as a whole.
                let count = paint
                    .as_array()
                    .map(Vec::len)
                    .filter(|len| (1..=8).contains(len))
                    .unwrap_or(8);
                for index in 0..count {
                    let item = paint.get(index).unwrap_or(paint);
                    fields.insert(place(format!("{name}-{}", index + 1)), item);
                }
            } else {
                fields.insert(place(name.into()), paint);
            }
        }
    }
    fields
}

// The palettes a choice shows, light first.
fn shown(base: &Theme, value: &Value) -> [Option<ResolvedTheme>; 2] {
    let pack = build::ship(&merged(base, value).0, Owner::Host, "");
    build::APPEARANCES.map(|appearance| {
        let prefs = crate::Prefs {
            appearance,
            ..Default::default()
        };
        crate::resolve(&pack, &prefs).ok()
    })
}

impl Repair {
    fn new(base: &Theme, before: &Value, theme: Value) -> Self {
        let mut moved = Vec::new();
        if before != &theme {
            let looks = [shown(base, before), shown(base, &theme)];
            // Completing a list or splitting a paint writes colors that look as they did.
            let alike = |place: &Moved| {
                let Moved::Color { color: name, look } = place else {
                    return false;
                };
                let slot = usize::from(*look == "dark");
                let [old, new] = looks
                    .each_ref()
                    .map(|look| look[slot].as_ref().and_then(|at| color(at, name)));
                old.is_some() && old == new
            };
            let mut after = written(&theme);
            for (place, paint) in written(before) {
                match after.remove(&place) {
                    Some(now) if now == paint || alike(&place) => {}
                    _ => moved.push(place),
                }
            }
            moved.extend(after.into_keys().filter(|place| !alike(place)));
            moved.sort_by(|a, b| a.order().cmp(&b.order()));
        }
        Self { theme, moved }
    }
}

fn remove(value: &mut Value, key: &str) {
    if let Some(map) = value.as_object_mut() {
        map.remove(key);
    }
}

fn discard(value: &mut Value, field: &Field) {
    match field {
        Field::Setting(path) => {
            if let Some((key, step)) = path.split_once('.') {
                remove(&mut value[key], step);
            } else {
                remove(value, path);
            }
        }
        Field::Colors => remove(value, "colors"),
        Field::Color(name, look) => {
            let parent = if name == "accent" {
                value
            } else {
                &mut value["colors"]
            };
            let key = build::place_in(name).map_or(name.as_str(), |(list, _)| list);
            if parent[key].get(LOOKS[1 - look]).is_some() && parent[key].get(LOOKS[*look]).is_some()
            {
                remove(&mut parent[key], LOOKS[*look]);
            } else {
                remove(parent, key);
            }
        }
        Field::Root => {}
    }
}

fn pairs<'a>(theme: &'a Theme, name: &'a str) -> Vec<(&'a str, f64)> {
    if let Some(own) = theme.own.get(name) {
        return own
            .on
            .iter()
            .map(|ground| (ground.as_str(), f64::from(own.usage.ratio())))
            .collect();
    }
    if let Some(fill) = name
        .strip_prefix("on-")
        .filter(|fill| theme.own.contains_key(*fill))
    {
        return vec![(fill, 4.5)];
    }
    crate::CONTRAST
        .iter()
        .filter(|(ink, ground, _)| ink.name() == name && *ground != Role::Selection)
        .map(|&(_, ground, need)| (ground.name(), build::ink_room(name, ground, need)))
        .collect()
}

fn reads(ink: Rgba, ground: Rgba, need: f64) -> bool {
    contrast(over(ink, ground), ground) + 1e-9 >= need
}

fn fit(at: &ResolvedTheme, theme: &Theme, name: &str, look: usize) -> Option<Rgba> {
    let start = color(at, name)?;
    let pairs: Vec<_> = pairs(theme, name)
        .into_iter()
        .filter_map(|(ground, need)| Some((color(at, ground)?, need)))
        .collect();
    if pairs.is_empty() {
        return None;
    }
    let search = |alpha| {
        build::walk(start, look, alpha, |ink| {
            Some(pairs.iter().all(|&(ground, need)| reads(ink, ground, need)))
        })
    };
    search(start.0[3]).or_else(|| (start.0[3] < 255).then(|| search(255))?)
}

struct Pin<'a> {
    key: &'a Keep,
    target: Rgba,
}

fn passes(base: &Theme, value: &Value, pin: Option<&Pin>) -> bool {
    let (theme, _, faults) = merged(base, value);
    if !faults.is_empty() || !build::misplaced(&theme).is_empty() {
        return false;
    }
    let pack = build::ship(&theme, Owner::Host, "");
    let mut kept = pin.is_none();
    let issues = crate::check_as(&pack, None, |at| {
        if let Some(pin) = pin
            && build::look_of(at.appearance) == pin.key.look
        {
            kept = color(at, &pin.key.color) == Some(pin.target);
        }
    });
    kept && issues.is_empty()
}

fn solve(base: &Theme, mut value: Value, pin: Option<&Pin>) -> Option<Value> {
    let held = |name: &str, look| pin.is_some_and(|pin| pin.key.matches(name, look));
    for _ in 0..5 {
        let (theme, fields, faults) = merged(base, &value);
        let misplaced = build::misplaced(&theme);
        if !faults.is_empty() || !misplaced.is_empty() {
            let before = value.clone();
            for fault in faults.iter().chain(&misplaced) {
                discard(&mut value, fields.get(fault.at.line)?);
            }
            prune(&mut value);
            if value == before {
                break;
            }
            continue;
        }

        let pack = build::ship(&theme, Owner::Host, "");
        let mut looks = [None, None];
        let issues = crate::check_as(&pack, None, |at| {
            looks[build::look_of(at.appearance)] = Some(at.clone());
        });
        if issues.is_empty()
            && pin.is_none_or(|pin| {
                looks[pin.key.look]
                    .as_ref()
                    .and_then(|at| color(at, &pin.key.color))
                    == Some(pin.target)
            })
        {
            return Some(value);
        }

        let before = value.clone();
        let mut moved = BTreeSet::new();
        let mut change = |name: &str, look, paint: &str| {
            if !held(name, look)
                && writable(&theme, name).is_ok()
                && !(paint == "auto" && theme.own.contains_key(name))
                && moved.insert((name.to_owned(), look))
            {
                put(
                    base,
                    &theme,
                    Some(&pack),
                    &mut value,
                    name,
                    Some(look),
                    Some(paint),
                );
            }
        };

        if let Some(pin) = pin {
            let Keep { color: name, look } = pin.key;
            let look = *look;
            let at = looks[look].as_ref()?;
            if color(at, name) != Some(pin.target) {
                put(
                    base,
                    &theme,
                    Some(&pack),
                    &mut value,
                    name,
                    Some(look),
                    Some(&pin.target.hex()),
                );
                continue;
            }
            if GROUNDS.contains(&name.as_str()) {
                if !build::in_look(pin.target, look) {
                    return None;
                }
                for other in GROUNDS {
                    if !build::in_look(color(at, other)?, look) {
                        change(other, look, "auto");
                    }
                }
            } else if !theme
                .own
                .get(name)
                .is_some_and(|own| own.usage == ColorUse::Fill)
            {
                for (ground, need) in pairs(&theme, name) {
                    let start = color(at, ground)?;
                    if reads(pin.target, start, need) || writable(&theme, ground).is_err() {
                        continue;
                    }
                    let near = build::walk(start, look, 255, |on| {
                        Some(
                            (!GROUNDS.contains(&ground) || build::in_look(on, look))
                                && reads(pin.target, on, need),
                        )
                    })?;
                    change(ground, look, &near.hex());
                }
            }
        }

        for issue in issues {
            let look = usize::from(issue.appearance == "dark");
            let at = looks[look].as_ref()?;
            let (ink, ground) = match &issue.about {
                About::Pair { ink, ground, .. } => (ink.as_str(), ground.as_str()),
                About::Marked { ground, .. } => ("text", ground.name()),
                About::Pressed { fill } => {
                    change(fill.name(), look, "auto");
                    continue;
                }
                About::Other => continue,
            };
            if held(ink, look) {
                continue;
            }
            if writable(&theme, ink).is_ok()
                && let Some(near) = fit(at, &theme, ink, look)
            {
                change(ink, look, &near.hex());
            } else if !held(ground, look) && build::paint_of(&theme, ground, look).is_some() {
                change(ground, look, "auto");
            } else {
                change(ink, look, "auto");
            }
        }
        if value == before {
            break;
        }
    }
    None
}

// Admit a field as a whole first, then try independent steps or looks.
fn admit(
    base: &Theme,
    result: &mut Value,
    pin: Option<&Pin>,
    key: &str,
    field: &Value,
    under_colors: bool,
) {
    let write = |trial: &mut Value, step: Option<(&str, &Value)>| {
        let parent = if under_colors {
            &mut trial["colors"]
        } else {
            trial
        };
        if let Some((step, part)) = step {
            if parent[key].is_null() || parent[key].is_object() {
                parent[key][step] = part.clone();
            }
        } else {
            parent[key] = field.clone();
        }
    };
    let mut trial = result.clone();
    write(&mut trial, None);
    if passes(base, &trial, pin) {
        *result = trial;
    } else if let Some(steps) = field.as_object() {
        for (step, part) in steps {
            let mut trial = result.clone();
            write(&mut trial, Some((step, part)));
            if passes(base, &trial, pin) {
                *result = trial;
            }
        }
    }
}

pub fn repair(base: &Theme, value: &Value, keep: Option<&Keep>) -> Result<Option<Repair>, String> {
    let (theme, fields, faults) = merged(base, value);
    if theme.unreadable || value.to_string().len() > super::MAX_BYTES {
        return Ok(None);
    }
    let pin = if let Some(key) = keep {
        writable(&theme, &key.color)?;
        if faults.iter().any(|fault| {
            matches!(fields.get(fault.at.line), Some(Field::Color(name, look)) if key.matches(name, *look))
        }) {
            return Ok(None);
        }
        let target = build::paint_of(&theme, &key.color, key.look)
            .filter(|paint| paint.named)
            .map(|paint| paint.color)
            .or_else(|| {
                let pack = build::ship(&theme, Owner::Host, "");
                let prefs = crate::Prefs {
                    appearance: build::APPEARANCES[key.look],
                    ..Default::default()
                };
                color(&crate::resolve(&pack, &prefs).ok()?, &key.color)
            });
        let Some(target) = target else {
            return Ok(None);
        };
        Some(Pin { key, target })
    } else {
        None
    };
    let pin = pin.as_ref();
    if let Some(result) = solve(base, value.clone(), pin) {
        return Ok(Some(Repair::new(base, value, result)));
    }
    let mut result = json!({});
    if value["colors"]["*"] == "auto" {
        result["colors"]["*"] = json!("auto");
    }
    if let Some(pin) = pin {
        let name = &pin.key.color;
        if let Some(fill) = name.strip_prefix("on-")
            && let Some(entry) = value["colors"].get(fill)
        {
            result["colors"][fill] = entry.clone();
        }
        let pack = build::ship(&theme, Owner::Host, "");
        put(
            base,
            &theme,
            Some(&pack),
            &mut result,
            name,
            Some(pin.key.look),
            Some(&pin.target.hex()),
        );
        let Some(fitted) = solve(base, result, Some(pin)) else {
            return Ok(None);
        };
        result = fitted;
    }
    for (key, field) in value.as_object().into_iter().flatten() {
        if key != "colors" {
            admit(base, &mut result, pin, key, field, false);
        }
    }
    for (name, entry) in value["colors"].as_object().into_iter().flatten() {
        if name != "*" {
            admit(base, &mut result, pin, name, entry, true);
        }
    }
    prune(&mut result);
    Ok(passes(base, &result, pin).then(|| Repair::new(base, value, result)))
}
