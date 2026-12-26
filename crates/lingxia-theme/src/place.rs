//! Reads a pack so that what is wrong with it is reported with its place in it.

use std::collections::BTreeMap;

use serde::de::{Deserialize, Deserializer, Error};
use serde_json::Value;

use crate::{AppColor, Appearances, LabelColor, Rgba};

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
            for look in ["light", "dark", "high-contrast-light", "high-contrast-dark"] {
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

impl<'de> Deserialize<'de> for LabelColor {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(deserializer)?;
        let Value::Object(looks) = value else {
            return color_at("on-color", value).map(LabelColor::Both);
        };
        let (mut light, mut dark) = (None, None);
        for (look, value) in looks {
            let slot = match look.as_str() {
                "light" => &mut light,
                "dark" => &mut dark,
                _ => {
                    return Err(D::Error::custom(format!(
                        "on-color: unknown look {look}; use light or dark"
                    )));
                }
            };
            *slot = Some(color_at::<D::Error>(&format!("on-color.{look}"), value)?);
        }
        Ok(LabelColor::Looks { light, dark })
    }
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
