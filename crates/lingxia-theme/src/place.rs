//! Reads a pack so that what is wrong with it is reported with its place in the file.

use std::collections::BTreeMap;

use serde::de::{Deserialize, Deserializer, Error};
use serde_json::Value;

use crate::{AppColor, Appearances, Rgba, color::closest};

/// The top level of a theme file: a pack's fields and the two only its file has.
const FILE_KEYS: [&str; 12] = [
    "$schema",
    "extends",
    "name",
    "version",
    "names",
    "appearance",
    "colors",
    "accent",
    "type",
    "shape",
    "space",
    "motion",
];

/// Why a theme file may not have `key` at its top level; `None` when it may.
pub fn unknown_key(key: &str) -> Option<String> {
    if FILE_KEYS.contains(&key) {
        return None;
    }
    let meant = closest(key, FILE_KEYS.into_iter())
        .map_or(String::new(), |name| format!("; did you mean {name}?"));
    Some(format!(
        "unknown key {key}{meant} (a theme has {})",
        FILE_KEYS.join(", ")
    ))
}

fn color_at<E: Error>(place: &str, value: Value) -> Result<Rgba, E> {
    Rgba::deserialize(value).map_err(|why| E::custom(format!("{place}: {why}")))
}

pub(crate) fn seed<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Rgba, D::Error> {
    color_at("accent.seed", Value::deserialize(deserializer)?)
}

pub(crate) fn app_colors<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<BTreeMap<String, AppColor>, D::Error> {
    BTreeMap::<String, Value>::deserialize(deserializer)?
        .into_iter()
        .map(|(name, value)| {
            for look in [
                "light",
                "dark",
                "high-contrast-light",
                "high-contrast-dark",
                "on-color",
            ] {
                if let Some(color) = value.get(look) {
                    color_at::<D::Error>(&format!("colors.{name}.{look}"), color.clone())?;
                }
            }
            AppColor::deserialize(value)
                .map(|color| (name.clone(), color))
                .map_err(|why| D::Error::custom(format!("colors.{name}: {why}")))
        })
        .collect()
}

impl<'de> Deserialize<'de> for Appearances {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let mut set = Self::default();
        let looks = BTreeMap::<String, BTreeMap<String, Value>>::deserialize(deserializer)?;
        for (look, colors) in looks {
            let colors = colors
                .into_iter()
                .map(|(role, value)| {
                    let color = color_at::<D::Error>(&format!("{look}.{role}"), value)?;
                    Ok((role, color))
                })
                .collect::<Result<_, D::Error>>()?;
            match look.as_str() {
                "light" => set.light = colors,
                "dark" => set.dark = colors,
                "high-contrast-light" => set.high_contrast_light = Some(colors),
                "high-contrast-dark" => set.high_contrast_dark = Some(colors),
                _ => {
                    return Err(D::Error::custom(format!(
                        "unknown look {look}; use light, dark, high-contrast-light or high-contrast-dark"
                    )));
                }
            }
        }
        Ok(set)
    }
}
