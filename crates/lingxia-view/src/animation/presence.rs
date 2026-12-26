//! Presence values: the paint a node enters from (`starting:`) or leaves toward (`exit:`),
//! applied over its resolved paint.
use super::transition::{Resolved, ShadowLayer};
use crate::protocol::{Record, field};
use crate::theme::Ink;

/// `base` with the paint fields of a pre-decoded state-style delta applied.
pub(crate) fn apply(
    record: &Record,
    base: &Resolved,
    pairs: &[(usize, serde_json::Value)],
    palette: &crate::theme::Palette,
    size: [f32; 2],
) -> Result<Resolved, String> {
    let invalid = || "VIEW_TRANSITION: invalid presence style".to_string();
    let mut resolved = base.clone();
    let color = |value: &serde_json::Value| {
        value
            .as_str()
            .ok_or_else(invalid)
            .and_then(|text| palette.resolve(text))
    };
    for (id, value) in pairs {
        match *id {
            field::OPACITY => {
                resolved.opacity = value
                    .as_f64()
                    .filter(|v| (0.0..=1.0).contains(v))
                    .ok_or_else(invalid)?
            }
            field::TRANSFORM => {
                // A subtree that cannot take a paint affine keeps jumping.
                if resolved.transform.is_some() {
                    let decomposed =
                        crate::scene::transform::StaticTransform::parse(value)?.decomposed(size);
                    resolved.transform = Some(if resolved.translate_only {
                        super::transition::Decomposed {
                            translate: decomposed.translate,
                            ..Default::default()
                        }
                    } else {
                        decomposed
                    });
                }
            }
            field::BACKGROUND => {
                if resolved.background.is_some() {
                    resolved.background = Some(color(value)?);
                }
            }
            // The inherited colour is the one already resolved.
            field::COLOR if value == "currentColor" => {}
            field::COLOR => {
                let named = value.as_str().ok_or_else(invalid)?;
                resolved.foreground = palette.ink(&Ink::named(record, named))?;
            }
            field::BORDER_COLOR => {
                if resolved.border.is_some() {
                    resolved.border = Some(color(value)?);
                }
            }
            field::BOX_SHADOW if resolved.shadows.is_some() => {
                let foreground = resolved.foreground;
                resolved.shadows = Some(
                    crate::scene::shadow::BoxShadow::parse(value)?
                        .into_iter()
                        .map(|layer| {
                            Ok(ShadowLayer {
                                offset: [f64::from(layer.offset_x), f64::from(layer.offset_y)],
                                blur: f64::from(layer.blur),
                                spread: f64::from(layer.spread),
                                color: if layer.color == "currentColor" {
                                    foreground
                                } else {
                                    palette.resolve(&layer.color)?
                                },
                            })
                        })
                        .collect::<Result<_, String>>()?,
                );
            }
            field::RING if resolved.ring.is_some() => {
                let foreground = resolved.foreground;
                resolved.ring = Some(match crate::scene::ring::Ring::parse(value)? {
                    Some(ring) => ring.resolve(|tint| {
                        if tint == "currentColor" {
                            Ok(foreground)
                        } else {
                            palette.resolve(tint)
                        }
                    })?,
                    None => Default::default(),
                });
            }
            // Other paint fields do not transition; layout fields are refused by the compiler.
            _ => {}
        }
    }
    Ok(resolved)
}
