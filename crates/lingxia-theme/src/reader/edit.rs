//! Edit one file color without turning a fitted paint into an unfitted one.

use super::{LOOKS, Owner, Theme, build, file, merged, prune};
use crate::{ColorUse, Pack};
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub struct Keep {
    pub(super) color: String,
    pub(super) look: usize,
}

impl Keep {
    pub fn read(value: &Value) -> Option<Self> {
        let color = value.get("color")?.as_str()?;
        let look = value.get("look")?.as_str()?;
        Some(Self {
            color: color.into(),
            look: LOOKS.iter().position(|name| *name == look)?,
        })
    }

    pub(super) fn matches(&self, name: &str, look: usize) -> bool {
        self.color == name && self.look == look
    }
}

pub(super) fn writable(theme: &Theme, name: &str) -> Result<(), String> {
    if name == "*" {
        return Err(
            r#"name one color to edit, or write "colors": { "*": "auto" } in the theme"#.into(),
        );
    }
    if name == "accent"
        || file::kind_of(name).is_some()
        || build::place_in(name).is_some()
        || theme.own.contains_key(name)
        || name.strip_prefix("on-").is_some_and(|fill| {
            theme
                .own
                .get(fill)
                .is_some_and(|own| own.usage == ColorUse::Fill)
        })
    {
        return Ok(());
    }
    if matches!(name, "chart" | "hue") {
        return Err(format!("name one color of {name}, such as {name}-1"));
    }
    Err(file::made(name).unwrap_or_else(|| {
        format!("{name} is not a theme color. Give a color of your own a use in colors first")
    }))
}

fn field<'a>(value: &'a Value, name: &str) -> Option<&'a Value> {
    if name == "accent" {
        value.get(name)
    } else {
        value["colors"].get(name)
    }
}

fn write(value: &mut Value, name: &str, entry: Value) {
    let parent = if name == "accent" {
        value
    } else {
        &mut value["colors"]
    };
    if entry.is_null() {
        if let Some(map) = parent.as_object_mut() {
            map.remove(name);
        }
    } else {
        parent[name] = entry;
    }
}

pub(super) fn at(entry: &Value, look: usize) -> Option<&Value> {
    if entry.is_object() {
        entry.get(LOOKS[look])
    } else {
        Some(entry)
    }
}

fn own_entry(own: &file::Own) -> Value {
    let mut entry = json!({"use": own.usage, "on": own.on});
    for (look, paint) in own.looks.iter().enumerate() {
        if let Some(paint) = paint {
            entry[LOOKS[look]] = json!(paint.color.hex());
        }
    }
    entry
}

fn complete_own(entry: &mut Value, pack: &Pack, name: &str) {
    if let Some(color) = pack.colors.get(name) {
        for (key, paint) in LOOKS.into_iter().zip([color.light, color.dark]) {
            if entry.get(key).is_none() {
                entry[key] = json!(paint.hex());
            }
        }
    }
}

fn inherited_own(base: &Theme, product: &mut Option<Pack>, name: &str) -> Option<Value> {
    let own = base.own.get(name)?;
    let mut entry = own_entry(own);
    if own.looks.iter().any(Option::is_none) {
        complete_own(
            &mut entry,
            product.get_or_insert_with(|| build::ship(base, Owner::Host, "")),
            name,
        );
    }
    Some(entry)
}

fn same(a: &Value, b: &Value) -> bool {
    a == b
        || a.as_str()
            .and_then(|s| file::parse_color(s).ok())
            .is_some_and(|color| b.as_str().and_then(|s| file::parse_color(s).ok()) == Some(color))
}

// A list replaces both looks. Leave holes for computed colors and freeze only written paints.
fn series(theme: &Theme, pack: &Pack, list: &str, look: usize) -> Vec<Value> {
    let colors = if look == 0 {
        &pack.appearance.light
    } else {
        &pack.appearance.dark
    };
    let mut items = vec![];
    for i in 0..8 {
        let name = format!("{list}-{}", i + 1);
        if let Some(paint) = build::paint_of(theme, &name, look) {
            items.resize(i, json!("auto"));
            items.push(json!(
                colors.get(&name).copied().unwrap_or(paint.color).hex()
            ));
        }
    }
    items
}

fn inherited_list(
    base: &Theme,
    colors: &Value,
    pack: &mut Option<Pack>,
    list: &str,
    slot: usize,
) -> Vec<Value> {
    if colors["*"] == "auto" || !base.lists.contains_key(list) {
        return vec![];
    }
    if let Some(items) = &base.lists[list][slot]
        && items.iter().flatten().all(|paint| paint.named)
    {
        let mut values = items
            .iter()
            .map(|paint| paint.map_or(json!("auto"), |p| json!(p.color.hex())))
            .collect();
        trim(&mut values);
        return values;
    }
    series(
        base,
        pack.get_or_insert_with(|| build::ship(base, Owner::Host, "")),
        list,
        slot,
    )
}

fn set_item(items: &mut Vec<Value>, index: usize, paint: Value) {
    if items.len() <= index {
        items.resize(index + 1, json!("auto"));
    }
    items[index] = paint;
}

fn trim(items: &mut Vec<Value>) {
    while items.last().is_some_and(|item| item == "auto") {
        items.pop();
    }
}

fn list_edit(
    base: &Theme,
    theme: &Theme,
    pack: &Pack,
    colors: &Value,
    (list, index): (&str, usize),
    look: Option<usize>,
    paint: Option<&str>,
) -> Value {
    let current = &colors[list];
    if paint.is_none()
        && (colors["*"] == "auto" || !base.lists.contains_key(list))
        && let Some(slot) = look
        && at(current, slot).is_some_and(|value| value == "auto")
        && at(current, 1 - slot).is_some_and(|value| value == "auto")
    {
        return json!({(LOOKS[1-slot]): "auto"});
    }
    let mut product = None;
    let mut entry = json!({});
    let mut inherited = true;
    for slot in 0..2 {
        if colors["*"] == "auto" && paint.is_none() && at(current, slot).is_none() {
            continue;
        }
        let mut items = current[LOOKS[slot]]
            .as_array()
            .cloned()
            .unwrap_or_else(|| series(theme, pack, list, slot));
        let original = inherited_list(base, colors, &mut product, list, slot);
        if look.is_none_or(|one| one == slot) {
            let replacement = paint
                .map(Value::from)
                .or_else(|| original.get(index).cloned())
                .unwrap_or(json!("auto"));
            set_item(&mut items, index, replacement);
            if paint.is_none() {
                trim(&mut items);
            }
        }
        inherited &=
            items.len() == original.len() && items.iter().zip(&original).all(|(a, b)| same(a, b));
        entry[LOOKS[slot]] = if items.is_empty() {
            json!("auto")
        } else {
            Value::Array(items)
        };
    }
    if inherited { Value::Null } else { entry }
}

pub(super) fn put(
    base: &Theme,
    theme: &Theme,
    pack: Option<&Pack>,
    value: &mut Value,
    name: &str,
    look: Option<usize>,
    paint: Option<&str>,
) {
    if let Some((list, index)) = build::place_in(name) {
        let entry = list_edit(
            base,
            theme,
            pack.expect("list paints"),
            &value["colors"],
            (list, index),
            look,
            paint,
        );
        write(value, list, entry);
        return;
    }
    // One color for both looks is fitted to each; written per look it is used as it stands.
    if let (None, Some(paint)) = (look, paint)
        && (name == "accent" || file::kind_of(name) == Some(file::Kind::One))
    {
        write(value, name, json!(paint));
        return;
    }
    let own = theme.own.get(name);
    let mut entry = field(value, name)
        .cloned()
        .unwrap_or_else(|| own.map(own_entry).unwrap_or(json!({})));
    if !entry.is_object() {
        let single = entry;
        entry = json!({});
        for slot in 0..2 {
            entry[LOOKS[slot]] = if single == "auto" || !single.is_string() {
                single.clone()
            } else {
                pack.and_then(|pack| build::color_of(pack, name, slot, false))
                    .map_or_else(|| single.clone(), |color| json!(color.hex()))
            };
        }
    }
    if own.is_some()
        && paint.is_some()
        && let Some(pack) = pack
    {
        complete_own(&mut entry, pack, name);
    }
    let mut original = inherited_own(base, &mut None, name);
    if let Some(fill) = name.strip_prefix("on-")
        && field(value, fill).is_some()
        && let Some((_, labels)) = base.labels.get(fill)
    {
        let mut inherited = json!({});
        for (key, paint) in LOOKS.into_iter().zip(labels) {
            if let Some(paint) = paint {
                inherited[key] = json!(paint.color.hex());
            }
        }
        original = Some(inherited);
    }
    for (slot, key) in LOOKS.into_iter().enumerate() {
        if look.is_some_and(|one| one != slot) {
            continue;
        }
        if let Some(paint) = paint {
            entry[key] = json!(paint);
        } else if let Some(old) = original.as_ref().and_then(|old| old.get(key)) {
            entry[key] = old.clone();
        } else if let Some(map) = entry.as_object_mut() {
            map.remove(key);
        }
    }
    if LOOKS.iter().all(|key| entry.get(*key).is_none())
        || (own.is_some() && original.as_ref() == Some(&entry))
    {
        entry = Value::Null;
    }
    if own.is_some() {
        let label = format!("on-{name}");
        if entry.is_null() && !base.own.contains_key(name) {
            write(value, &label, Value::Null);
        } else if let Some((_, labels)) = base.labels.get(name) {
            // Replacing a fill replaces its label too. Carry the inherited looks with it.
            let mut text = field(value, &label).cloned().unwrap_or(json!({}));
            if let Some(map) = text.as_object_mut() {
                for (key, paint) in LOOKS.into_iter().zip(labels) {
                    let Some(paint) = paint else { continue };
                    let inherited = json!(paint.color.hex());
                    if entry.is_null() {
                        if map.get(key) == Some(&inherited) {
                            map.remove(key);
                        }
                    } else if field(value, name).is_none() {
                        map.entry(key).or_insert(inherited);
                    }
                }
                if map.is_empty() {
                    text = Value::Null;
                }
                write(value, &label, text);
            }
        }
    }
    write(value, name, entry);
}

pub(super) fn changed(
    base: &Theme,
    theme: &Theme,
    value: &Value,
) -> BTreeMap<&'static str, Vec<String>> {
    let mut result = BTreeMap::new();
    let mut product = None;
    for (slot, look) in LOOKS.into_iter().enumerate() {
        let mut names = Vec::new();
        if value.get("accent").and_then(|v| at(v, slot)).is_some() {
            names.push("accent".into());
        }
        for (name, entry) in value["colors"].as_object().into_iter().flatten() {
            if name == "*" {
                continue;
            }
            let Some(one) = at(entry, slot) else { continue };
            if matches!(name.as_str(), "chart" | "hue") {
                let original = inherited_list(base, &value["colors"], &mut product, name, slot);
                let items = one.as_array();
                if one == "auto" && original.is_empty() && !entry[LOOKS[1 - slot]].is_array() {
                    names.extend((1..=8).map(|i| format!("{name}-{i}")));
                    continue;
                }
                for i in 0..8 {
                    let item = items.and_then(|items| items.get(i));
                    let inherited = original.get(i);
                    if item == inherited
                        || item.zip(inherited).is_some_and(|(a, b)| same(a, b))
                        || item.is_none() && inherited.is_some_and(|v| v == "auto")
                    {
                        continue;
                    }
                    if item.is_some_and(|v| v == "auto")
                        && inherited.is_none()
                        && items.is_some_and(|items| i + 1 < items.len())
                    {
                        continue;
                    }
                    names.push(format!("{name}-{}", i + 1));
                }
            } else if writable(theme, name).is_ok() {
                if inherited_own(base, &mut product, name)
                    .as_ref()
                    .and_then(|own| own.get(look))
                    .is_some_and(|v| same(v, one))
                {
                    continue;
                }
                if let Some(fill) = name.strip_prefix("on-")
                    && field(value, fill).is_some()
                    && let Some(label) = base.labels.get(fill).and_then(|(_, labels)| labels[slot])
                    && same(one, &json!(label.color.hex()))
                {
                    continue;
                }
                names.push(name.clone());
            }
        }
        result.insert(look, names);
    }
    result
}

pub fn with_color(
    base: &Theme,
    mut value: Value,
    name: &str,
    look: Option<usize>,
    paint: Option<&str>,
) -> Result<Value, String> {
    if value == "auto" {
        value = json!({});
    }
    if !value.is_object()
        || value
            .get("colors")
            .is_some_and(|colors| !colors.is_object())
    {
        return Err("argument 1: a theme and its colors must be objects".into());
    }
    prune(&mut value);
    let (theme, _, _) = merged(base, &value);
    writable(&theme, name).map_err(|why| format!("argument 2: {why}"))?;
    if paint == Some("auto") && theme.own.contains_key(name) {
        return Err(format!(
            "argument 3: {name} needs a color of your own. Use null to take it out"
        ));
    }
    if paint.is_none() {
        let changes = changed(base, &theme, &value);
        if !LOOKS.iter().enumerate().any(|(i, key)| {
            look.is_none_or(|slot| slot == i) && changes[key].iter().any(|color| color == name)
        }) {
            return Ok(value);
        }
    }
    let pack = (build::place_in(name).is_some()
        || field(&value, name).is_some_and(Value::is_string)
        || theme
            .own
            .get(name)
            .is_some_and(|own| own.looks.iter().any(Option::is_none)))
    .then(|| build::ship(&theme, Owner::Host, ""));
    put(base, &theme, pack.as_ref(), &mut value, name, look, paint);
    prune(&mut value);
    Ok(value)
}
