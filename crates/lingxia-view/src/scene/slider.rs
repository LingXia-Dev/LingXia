use crate::protocol::Record;
use crate::protocol::field;
use crate::scene::glass::ResolvedGlassMaterial;
use crate::scene::paint::Paint;
use serde::Serialize;
use std::sync::Arc;

/// The default thumb's diameter.
pub const THUMB: f32 = 24.0;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SliderSnapshot {
    pub min: f64,
    pub max: f64,
    pub step: f64,
    pub value: f64,
    /// Track ends inside the control box: the start and end padding plus the thumb's half
    /// width; bottom and top on a vertical slider.
    pub inset: [f32; 2],
    /// `orientation="vertical"`: the track runs up the box, `min` at the bottom.
    #[serde(skip)]
    pub vertical: bool,
    pub enabled: bool,
    pub on_change: Option<u64>,
    /// A second value drawn behind the range (buffered media); clamped, never snapped.
    pub secondary: Option<f64>,
    /// `aria-valuetext`: how the value reads aloud, in place of the number.
    pub text: Option<String>,
    /// The values this thumb may take: the whole range, or up to the thumb it shares a track with.
    #[serde(skip)]
    pub limit: [f64; 2],
    /// On a shared track: the other thumb's value, and whether this is the upper thumb.
    #[serde(skip)]
    pub pair: Option<(f64, bool)>,
}

impl SliderSnapshot {
    pub(crate) fn from_record(record: &Record) -> Result<Self, String> {
        let number = |field, default| {
            record
                .fields
                .iter()
                .find(|(id, _)| *id == field)
                .and_then(|(_, v)| v.as_f64())
                .unwrap_or(default)
        };
        let min = number(43, 0.0);
        let max = number(44, 100.0);
        let step = number(45, 1.0);
        let value = number(42, min);
        if ![min, max, step, value]
            .iter()
            .all(|v| v.is_finite() && v.abs() <= 1e9)
            || max <= min
            || step <= 0.0
            || step > max - min
            || (max - min) / step > 1e6
            || min + step == min
            || max - step == max
        {
            return Err("VIEW_SLIDER: invalid range or precision".into());
        }
        if record
            .string(field::ARIA_LABEL)
            .is_none_or(|label| label.trim().is_empty())
        {
            return Err("VIEW_SLIDER: aria-label is required".into());
        }
        let enabled = record.number(field::ENABLED) != Some(0.0);
        let other = record
            .fields
            .iter()
            .find(|(id, _)| *id == field::SLIDER_OTHER)
            .and_then(|(_, v)| v.as_f64());
        let pair = match (other, record.string(field::SLIDER_THUMB)) {
            (Some(other), Some(thumb)) => Some((other.clamp(min, max), thumb == "upper")),
            (None, None) => None,
            _ => return Err("VIEW_SLIDER: a thumb of a pair needs the other thumb's value".into()),
        };
        let limit = match pair {
            Some((other, true)) => [other, max],
            Some((other, false)) => [min, other],
            None => [min, max],
        };
        let mut result = Self {
            min,
            max,
            step,
            value,
            inset: [THUMB / 2.0; 2],
            vertical: record.number(field::VERTICAL) == Some(1.0),
            enabled,
            on_change: enabled
                .then(|| {
                    record
                        .fields
                        .iter()
                        .find(|(id, _)| *id == field::ON_SLIDER_CHANGE)
                        .and_then(|(_, v)| v.as_u64())
                })
                .flatten(),
            secondary: record
                .fields
                .iter()
                .find(|(id, _)| *id == field::SLIDER_SECONDARY)
                .and_then(|(_, v)| v.as_f64())
                .map(|v| v.clamp(min, max)),
            text: record.string(field::ARIA_VALUE_TEXT).map(str::to_owned),
            limit,
            pair,
        };
        result.value = result.normalize(value);
        Ok(result)
    }

    pub(crate) fn normalize(&self, value: f64) -> f64 {
        let value = value.clamp(self.min, self.max);
        let snapped = (self.min + ((value - self.min) / self.step + 0.5).floor() * self.step)
            .clamp(self.min, self.max);
        let snapped = if (self.max - value).abs() < (snapped - value).abs() {
            self.max
        } else {
            snapped
        };
        snapped.clamp(self.limit[0], self.limit[1])
    }
}

/// One slider part as authored (`thumb:`, `track:` …); unset values take the part's default.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Part {
    pub background: Option<String>,
    pub width: Option<f32>,
    pub height: Option<f32>,
    pub radius: Option<f32>,
    pub border: f32,
    pub border_color: Option<String>,
    pub shadow: Option<serde_json::Value>,
    pub ring: Option<serde_json::Value>,
    pub scale: [f32; 2],
    pub glass: Option<String>,
}

impl Default for Part {
    fn default() -> Self {
        Self {
            background: None,
            width: None,
            height: None,
            radius: None,
            border: 0.0,
            border_color: None,
            shadow: None,
            ring: None,
            scale: [1.0; 2],
            glass: None,
        }
    }
}

impl Part {
    /// The part in `id` of the record as its current state draws it.
    pub(crate) fn of(record: &Record, id: usize) -> Result<Self, String> {
        match record.get(id) {
            Some(value) => Self::parse(value),
            None => Ok(Self::default()),
        }
    }

    fn parse(value: &serde_json::Value) -> Result<Self, String> {
        let mut part = Self::default();
        let mut corners: Option<f32> = None;
        for (id, value) in crate::protocol::part_style(value)? {
            let number = value.as_f64().map(|v| v as f32);
            match id {
                field::BACKGROUND => part.background = value.as_str().map(str::to_owned),
                field::WIDTH => part.width = number,
                field::HEIGHT => part.height = number,
                field::RADIUS => part.radius = number,
                field::RADIUS_TOP_LEFT
                | field::RADIUS_TOP_RIGHT
                | field::RADIUS_BOTTOM_RIGHT
                | field::RADIUS_BOTTOM_LEFT => {
                    corners = Some(corners.unwrap_or(f32::MAX).min(number.unwrap_or(0.0)))
                }
                field::BORDER_COLOR => part.border_color = value.as_str().map(str::to_owned),
                field::BOX_SHADOW => part.shadow = Some(value),
                field::RING => part.ring = Some(value),
                field::GLASS => part.glass = value.as_str().map(str::to_owned),
                field::TRANSFORM => {
                    let scale = crate::scene::transform::StaticTransform::parse(&value)?
                        .decomposed([0.0; 2])
                        .scale;
                    part.scale = scale.map(|v| v as f32);
                }
                _ => part.border = part.border.max(number.unwrap_or(0.0)),
            }
        }
        part.radius = corners.or(part.radius);
        Ok(part)
    }
}

/// The thumb's widest state: the track ends stay put while it grows on press or focus.
pub(crate) fn widest_thumb(record: &Record) -> Result<f32, String> {
    use crate::protocol::state;
    let mut widest = Part::of(record, field::THUMB_STYLE)?.width.unwrap_or(THUMB);
    for state_id in [state::PRESSED, state::HOVER, state::FOCUS_VISIBLE] {
        let Some(delta) = record.state_style(state_id) else {
            continue;
        };
        for (id, value) in delta {
            if *id == field::THUMB_STYLE {
                widest = widest.max(Part::parse(value)?.width.unwrap_or(THUMB));
            }
        }
    }
    Ok(widest)
}

/// Where a slider's parts sit in the scene's commands: track, secondary, range, thumb, border.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct SliderPaint {
    slots: [Option<usize>; 5],
    /// Turned a quarter: a line's thickness is its width, and the thumb's width its height.
    pub(crate) vertical: bool,
}

/// The eased values of a slider's parts: line thicknesses, thumb size and radius, and colours.
#[derive(Clone, Debug, PartialEq)]
pub struct PartValues {
    /// Track, secondary and range thickness; thumb width, height and radius.
    sizes: [f64; 6],
    /// Track, secondary, range, thumb and border colours.
    colors: [[u8; 4]; 5],
    // Keep the lens alive through release, including a reversal before it settles.
    lens: Option<Arc<ResolvedGlassMaterial>>,
}

impl PartValues {
    pub(crate) fn thumb_cover(&self) -> Option<[u8; 4]> {
        (self.lens.is_some() && self.colors[3][3] > 0).then_some(self.colors[3])
    }

    pub(crate) fn mix(&self, to: &Self, t: f64) -> Self {
        Self {
            lens: if t >= 1.0 {
                to.lens.clone()
            } else {
                to.lens.clone().or_else(|| self.lens.clone())
            },
            sizes: std::array::from_fn(|i| self.sizes[i] + (to.sizes[i] - self.sizes[i]) * t),
            colors: std::array::from_fn(|i| {
                crate::animation::transition::mix_oklab(self.colors[i], to.colors[i], t)
            }),
        }
    }
}

impl SliderPaint {
    pub(crate) fn values(&self, commands: &[Paint]) -> PartValues {
        let mut values = PartValues {
            sizes: [0.0; 6],
            colors: [[0; 4]; 5],
            lens: None,
        };
        for (slot, command) in self.slots.iter().enumerate() {
            match command.map(|index| &commands[index]) {
                Some(Paint::Rect {
                    color,
                    bounds,
                    radius,
                    ..
                }) => {
                    values.colors[slot] = *color;
                    // Read as the horizontal slider it was drawn as.
                    let [along, across] = if self.vertical {
                        [bounds[3], bounds[2]]
                    } else {
                        [bounds[2], bounds[3]]
                    };
                    if slot < 3 {
                        values.sizes[slot] = f64::from(across);
                    } else {
                        values.sizes[3..].copy_from_slice(&[along, across, *radius].map(f64::from));
                    }
                }
                Some(Paint::Backdrop { clip, glass, .. }) if slot == 3 => {
                    values.lens = glass.as_deref().copied().map(Arc::new);
                    values.colors[slot] = [255, 255, 255, 0];
                    let [along, across] = if self.vertical {
                        [clip.bounds[3], clip.bounds[2]]
                    } else {
                        [clip.bounds[2], clip.bounds[3]]
                    };
                    values.sizes[3..].copy_from_slice(&[along, across, clip.radius].map(f64::from));
                }
                Some(Paint::Border { color, .. }) => values.colors[slot] = *color,
                _ => {}
            }
        }
        values
    }

    /// The node's commands (from `first`) with the parts resized and recoloured about their centres.
    pub(crate) fn apply(
        &self,
        commands: &[Paint],
        first: usize,
        values: &PartValues,
    ) -> Vec<Paint> {
        let mut out = commands.to_vec();
        let was = match self.slots[3].map(|index| &commands[index - first]) {
            Some(Paint::Rect { bounds, .. }) => *bounds,
            Some(Paint::Backdrop { clip, .. }) => clip.bounds,
            _ => return out,
        };
        let [w, h, r] = [values.sizes[3], values.sizes[4], values.sizes[5]].map(|v| v as f32);
        let [w, h] = if self.vertical { [h, w] } else { [w, h] };
        let centre = [was[0] + was[2] / 2.0, was[1] + was[3] / 2.0];
        let grown = [centre[0] - w / 2.0, centre[1] - h / 2.0, w, h];
        // Lines thicken across the track: vertically on a horizontal slider, sideways on a vertical one.
        let across = usize::from(!self.vertical);
        for (offset, paint) in out.iter_mut().enumerate() {
            let slot = self
                .slots
                .iter()
                .position(|slot| *slot == Some(first + offset));
            match (slot, paint) {
                (
                    Some(slot @ 0..3),
                    Paint::Rect {
                        color,
                        bounds,
                        radius,
                        ..
                    },
                ) => {
                    let height = values.sizes[slot] as f32;
                    let middle = bounds[across] + bounds[across + 2] / 2.0;
                    // A fully rounded line stays fully rounded as it thickens.
                    *radius = if *radius >= bounds[across + 2] / 2.0 - 0.01 {
                        height / 2.0
                    } else {
                        radius.min(height / 2.0)
                    };
                    bounds[across] = middle - height / 2.0;
                    bounds[across + 2] = height;
                    *color = values.colors[slot];
                }
                (Some(3), thumb) => {
                    *thumb = match values.lens.as_deref() {
                        Some(material) => thumb_lens(*material, grown, r),
                        None => Paint::Rect {
                            bounds: grown,
                            radius: r,
                            corners: None,
                            color: values.colors[3],
                        },
                    };
                }
                (
                    Some(4),
                    Paint::Border {
                        color,
                        bounds,
                        radius,
                        ..
                    },
                ) => {
                    *bounds = grown;
                    *radius = r;
                    *color = values.colors[4];
                }
                (None, Paint::Shadow { bounds, radius, .. }) if *bounds == was => {
                    *bounds = grown;
                    *radius = r;
                }
                _ => {}
            }
        }
        out
    }
}

fn thumb_lens(material: ResolvedGlassMaterial, bounds: [f32; 4], radius: f32) -> Paint {
    Paint::Backdrop {
        node: 0,
        clip: crate::scene::node::ClipSnapshot {
            bounds,
            radius,
            radii: None,
            transform: None,
        },
        blur: material.blur_radius,
        saturation: material.saturation,
        opacity: 1.0,
        brightness_clamp: None,
        glass: Some(Box::new(material)),
        glass_shapes: None,
    }
}

/// What a thumb with `glass` is made of; `shows` is whether it can be a lens here.
fn thumb_material(
    thumb: &Part,
    palette: &crate::theme::Palette,
    shows: bool,
) -> Option<ResolvedGlassMaterial> {
    let variant = thumb.glass.as_deref().filter(|v| *v != "none")?;
    let surface = palette.role(lingxia_theme::Role::Surface);
    let dark = u16::from(surface[0]) + u16::from(surface[1]) + u16::from(surface[2]) < 384;
    // Active lenses have transparent thumb fills. Keep their solid fallback visible.
    let mut lens = crate::scene::glass::resolve_from_theme(variant, dark, false, palette)?;
    lens.text_range = [0.0, 1.0];
    lens.lens = true;
    // The thumb moves and grows as the finger does; a light of its own would redraw it at rest.
    lens.interactive = false;
    lens.fallback_fill = palette
        .role(lingxia_theme::Role::Knob)
        .map(|v| f32::from(v) / 255.0);
    lens.fallback_fill[3] = 1.0;
    if !shows {
        lens.mode = crate::scene::glass::GlassTier::Solid;
    }
    Some(lens)
}

/// A lens swells to refract what it passes over; an opaque knob that size would hide the track.
fn thumb_scale(thumb: &Part, lens: Option<&ResolvedGlassMaterial>) -> [f32; 2] {
    match lens {
        Some(lens) if lens.mode == crate::scene::glass::GlassTier::Solid => [1.0; 2],
        _ => thumb.scale,
    }
}

/// Draws the track, secondary, range and thumb at `[left, width, center]` of the control box.
pub(crate) fn paint(
    range: &SliderSnapshot,
    record: &Record,
    [left, width, center]: [f32; 3],
    accent: [u8; 4],
    palette: &crate::theme::Palette,
    shows_glass: bool,
    commands: &mut Vec<crate::scene::paint::Paint>,
) -> Result<SliderPaint, String> {
    let mut slots = SliderPaint::default();
    use lingxia_theme::Role;
    let start = left + range.inset[0];
    let track_width = (width - range.inset[0] - range.inset[1]).max(0.0);
    let share = |value: f64| ((value - range.min) / (range.max - range.min)) as f32;
    let fill = |part: &Part, role: [u8; 4]| match part.background.as_deref() {
        Some("currentColor") => Ok(accent),
        Some(value) => palette.resolve(value),
        None => Ok(role),
    };
    // A disabled slider greys what the author left at its defaults.
    let lit = if range.enabled {
        accent
    } else {
        palette.role(Role::TextFaint)
    };
    let track = Part::of(record, field::TRACK_STYLE)?;
    let thickness = track.height.unwrap_or(4.0);
    let mut line =
        |slot: usize, part: &Part, default: [u8; 4], [from, to]: [f32; 2]| -> Result<(), String> {
            let height = part.height.unwrap_or(thickness);
            slots.slots[slot] = Some(commands.len());
            commands.push(Paint::Rect {
                corners: None,
                color: fill(part, default)?,
                bounds: [
                    start + track_width * from,
                    center - height / 2.0,
                    track_width * (to - from).max(0.0),
                    height,
                ],
                radius: part.radius.unwrap_or(height / 2.0).min(height / 2.0),
            });
            Ok(())
        };
    // Two thumbs share one track: the lower draws it and the range between them, and the
    // upper, painted above, adds only its thumb.
    if !matches!(range.pair, Some((_, true))) {
        line(0, &track, palette.role(Role::Line), [0.0, 1.0])?;
        if let Some(secondary) = range.secondary {
            let part = Part::of(record, field::SECONDARY_STYLE)?;
            line(
                1,
                &part,
                palette.role(Role::TextFaint),
                [0.0, share(secondary)],
            )?;
        }
        let filled = match range.pair {
            Some((other, _)) => [share(range.value), share(other)],
            None => [0.0, share(range.value)],
        };
        line(2, &Part::of(record, field::RANGE_STYLE)?, lit, filled)?;
    }
    let thumb = Part::of(record, field::THUMB_STYLE)?;
    let glass_material = if range.enabled {
        thumb_material(&thumb, palette, shows_glass)
    } else {
        None
    };
    let scale = thumb_scale(&thumb, glass_material.as_ref());
    let [w, h] = [
        thumb.width.unwrap_or(THUMB) * scale[0],
        thumb.height.or(thumb.width).unwrap_or(THUMB) * scale[1],
    ];
    let bounds = [
        start + track_width * share(range.value) - w / 2.0,
        center - h / 2.0,
        w,
        h,
    ];
    let radius = thumb.radius.unwrap_or(f32::MAX).min(w.min(h) / 2.0);
    if glass_material.is_none()
        && let Some(source) = &thumb.shadow
    {
        for shadow in crate::scene::shadow::BoxShadow::parse(source)?
            .into_iter()
            .rev()
        {
            let color = if shadow.color == "currentColor" {
                accent
            } else {
                palette.resolve(&shadow.color)?
            };
            commands.push(Paint::Shadow {
                shadow,
                color,
                bounds,
                radius,
            });
        }
    }
    slots.slots[3] = Some(commands.len());
    if let Some(material) = glass_material {
        commands.push(thumb_lens(material, bounds, radius));
    } else {
        commands.push(Paint::Rect {
            corners: None,
            color: fill(&thumb, lit)?,
            bounds,
            radius,
        });
    }
    if thumb.border > 0.0 {
        slots.slots[4] = Some(commands.len());
        commands.push(Paint::Border {
            color: match thumb.border_color.as_deref() {
                Some("currentColor") | None => accent,
                Some(value) => palette.resolve(value)?,
            },
            bounds,
            widths: [thumb.border; 4],
            radius,
            corners: None,
            style: crate::scene::border::LineStyle::Solid,
        });
    }
    thumb_ring(&thumb, bounds, radius, accent, palette, commands)?;
    Ok(slots)
}

/// Turns a horizontal slider's paint, drawn along the box's `[top, height]`, a quarter so the
/// track's start sits at the bottom. `turn` is the box's top doubled plus its height. Every part
/// is symmetric across the track, so only bounds move; a thumb's shadow keeps falling down.
pub(crate) fn turn_up(commands: &mut [Paint], turn: f32) {
    for paint in commands {
        match paint {
            Paint::Rect { bounds, .. }
            | Paint::Border { bounds, .. }
            | Paint::Shadow { bounds, .. } => {
                let [x, y, w, h] = *bounds;
                *bounds = [y, turn - x - w, h, w];
            }
            Paint::Backdrop { clip, .. } => {
                let [x, y, w, h] = clip.bounds;
                clip.bounds = [y, turn - x - w, h, w];
            }
            _ => {}
        }
    }
}

/// A thumb's `ring-*`: strokes around (or inside) the knob, `currentColor` being the accent.
fn thumb_ring(
    thumb: &Part,
    bounds: [f32; 4],
    radius: f32,
    accent: [u8; 4],
    palette: &crate::theme::Palette,
    commands: &mut Vec<Paint>,
) -> Result<(), String> {
    let Some(ring) = thumb
        .ring
        .as_ref()
        .map(crate::scene::ring::Ring::parse)
        .transpose()?
        .flatten()
    else {
        return Ok(());
    };
    ring.resolve(|tint| {
        if tint == "currentColor" {
            Ok(accent)
        } else {
            palette.resolve(tint)
        }
    })?
    .paint(
        &crate::scene::ring::RingBox {
            bounds,
            radius,
            corners: None,
            border: [thumb.border; 4],
        },
        commands,
    );
    Ok(())
}

/// A switch track's width and height: its `track:` part, else 52 × 32.
pub(crate) fn switch_track(record: &Record) -> [f32; 2] {
    let track = Part::of(record, field::TRACK_STYLE).unwrap_or_default();
    [track.width.unwrap_or(52.0), track.height.unwrap_or(32.0)]
}

/// A switch at the inline end `right` of its content box, centred on `center`.
pub(crate) struct Switch {
    pub right: f32,
    pub center: f32,
    pub checked: bool,
    pub pressed: bool,
    /// Right to left: on puts the thumb at the track's left, the end in that direction.
    pub rtl: bool,
    /// The track when on, when on and pressed, and when off.
    pub on: [u8; 4],
    pub on_pressed: [u8; 4],
    pub off: [u8; 4],
    pub press_layer: [u8; 4],
    pub shows_glass: bool,
}

/// The colour of a mark filled with `value` while pressed: a solid role's own pressed shade, else
/// its `resting` colour mixed 14 % toward black, as the theme derives those shades.
pub(crate) fn pressed_fill(
    value: &str,
    resting: [u8; 4],
    palette: &crate::theme::Palette,
) -> [u8; 4] {
    use lingxia_theme::{Color, Role};
    match crate::theme::parse(value) {
        Ok(Color::Role(Role::AccentSolid, 100)) => palette.role(Role::AccentSolidPressed),
        Ok(Color::Role(Role::DangerSolid, 100)) => palette.role(Role::DangerSolidPressed),
        _ => {
            let [r, g, b, a] = resting;
            let deep = |c: u8| (f32::from(c) * 0.86).round() as u8;
            [deep(r), deep(g), deep(b), a]
        }
    }
}

/// Draws a switch's track and thumb; the thumb rests `gap` inside the track at either end.
pub(crate) fn paint_switch(
    switch: &Switch,
    record: &Record,
    palette: &crate::theme::Palette,
    commands: &mut Vec<Paint>,
) -> Result<(SliderPaint, [f32; 4], f32), String> {
    let mut slots = SliderPaint::default();
    let track = Part::of(record, field::TRACK_STYLE)?;
    let thumb = Part::of(record, field::THUMB_STYLE)?;
    let [width, height] = [track.width.unwrap_or(52.0), track.height.unwrap_or(32.0)];
    let left = switch.right - width;
    let bounds = [left, switch.center - height / 2.0, width, height];
    let radius = track.radius.unwrap_or(f32::MAX).min(height / 2.0);
    let fill = |part: &Part, default: [u8; 4]| match part.background.as_deref() {
        Some("currentColor") => Ok(switch.on),
        Some(value) => palette.resolve(value),
        None => Ok(default),
    };
    let glass_material = thumb_material(&thumb, palette, switch.shows_glass);
    // A lens is the press's own feedback, and the track keeps its colour under it.
    let pressed = switch.pressed
        && glass_material
            .as_ref()
            .is_none_or(|lens| lens.mode == crate::scene::glass::GlassTier::Solid);
    // A pressed track deepens, on or off, authored or not: the text-colour layer would lighten
    // it in dark. Only a translucent off track takes the layer.
    let resting = fill(
        &track,
        if switch.checked {
            switch.on
        } else {
            switch.off
        },
    )?;
    let deepened = pressed && (switch.checked || resting[3] == 255);
    let color = if !deepened {
        resting
    } else if switch.checked {
        match track.background.as_deref() {
            None | Some("currentColor") => switch.on_pressed,
            Some(value) => pressed_fill(value, resting, palette),
        }
    } else {
        let deep = |c: u8| (f32::from(c) * 0.86).round() as u8;
        [deep(resting[0]), deep(resting[1]), deep(resting[2]), 255]
    };
    slots.slots[0] = Some(commands.len());
    commands.push(Paint::Rect {
        corners: None,
        color,
        bounds,
        radius,
    });
    if pressed && !deepened {
        commands.push(Paint::Rect {
            corners: None,
            color: switch.press_layer,
            bounds,
            radius,
        });
    }
    let size = [
        thumb.width.unwrap_or(24.0),
        thumb.height.or(thumb.width).unwrap_or(24.0),
    ];
    let gap = ((height - size[1]) / 2.0).max(0.0);
    // A held default thumb stretches toward the side it will move to.
    let stretch = if switch.pressed && thumb.width.is_none() {
        6.0
    } else {
        0.0
    };
    let scale = thumb_scale(&thumb, glass_material.as_ref());
    let [w, h] = [(size[0] + stretch) * scale[0], size[1] * scale[1]];
    let middle = if switch.checked != switch.rtl {
        left + width - gap - (size[0] + stretch) / 2.0
    } else {
        left + gap + (size[0] + stretch) / 2.0
    };
    let knob = [middle - w / 2.0, switch.center - h / 2.0, w, h];
    let round = thumb.radius.unwrap_or(f32::MAX).min(w.min(h) / 2.0);
    if glass_material.is_none()
        && let Some(source) = &thumb.shadow
    {
        for shadow in crate::scene::shadow::BoxShadow::parse(source)?
            .into_iter()
            .rev()
        {
            let color = if shadow.color == "currentColor" {
                switch.on
            } else {
                palette.resolve(&shadow.color)?
            };
            commands.push(Paint::Shadow {
                shadow,
                color,
                bounds: knob,
                radius: round,
            });
        }
    }
    slots.slots[3] = Some(commands.len());
    if let Some(material) = glass_material {
        commands.push(thumb_lens(material, knob, round));
    } else {
        commands.push(Paint::Rect {
            corners: None,
            color: fill(&thumb, palette.role(lingxia_theme::Role::Knob))?,
            bounds: knob,
            radius: round,
        });
    }
    if thumb.border > 0.0 {
        slots.slots[4] = Some(commands.len());
        commands.push(Paint::Border {
            color: match thumb.border_color.as_deref() {
                Some("currentColor") | None => switch.on,
                Some(value) => palette.resolve(value)?,
            },
            bounds: knob,
            widths: [thumb.border; 4],
            radius: round,
            corners: None,
            style: crate::scene::border::LineStyle::Solid,
        });
    }
    thumb_ring(&thumb, knob, round, switch.on, palette, commands)?;
    Ok((slots, bounds, radius))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn high_contrast_preserves_the_active_lens_as_a_solid_thumb() {
        let palette = crate::theme::Palette::builtin_for(false, true);
        let thumb = Part {
            glass: Some("clear".into()),
            ..Part::default()
        };
        let material = thumb_material(&thumb, &palette, true).unwrap();
        assert_eq!(material.mode, crate::scene::glass::GlassTier::Solid);
        assert_eq!(material.fallback_fill[3], 1.0);
        assert_eq!(material.text_range, [0.0, 1.0]);
        assert!(material.lens && !material.interactive);
    }

    #[test]
    fn a_lens_swells_only_where_it_is_glass() {
        let mut thumb = Part {
            glass: Some("clear".into()),
            scale: [1.15, 1.55],
            ..Part::default()
        };
        let scale = |thumb: &Part, high_contrast, shows| {
            let palette = crate::theme::Palette::builtin_for(false, high_contrast);
            thumb_scale(thumb, thumb_material(thumb, &palette, shows).as_ref())
        };
        assert_eq!(scale(&thumb, false, true), [1.15, 1.55]);
        assert_eq!(scale(&thumb, false, false), [1.0, 1.0]);
        assert_eq!(scale(&thumb, true, true), [1.0, 1.0]);
        thumb.glass = None;
        assert_eq!(scale(&thumb, true, false), [1.15, 1.55]);
    }

    fn rect(color: [u8; 4], bounds: [f32; 4], radius: f32) -> Paint {
        Paint::Rect {
            corners: None,
            color,
            bounds,
            radius,
        }
    }

    #[test]
    fn a_lens_reverses_without_losing_its_background() {
        let slider = SliderPaint {
            slots: [None, None, None, Some(0), None],
            vertical: false,
        };
        let solid = [rect([255; 4], [10.0, 10.0, 20.0, 20.0], 10.0)];
        let lens = [thumb_lens(
            ResolvedGlassMaterial::shipped("clear", false),
            [4.0, 8.0, 32.0, 24.0],
            12.0,
        )];
        let rest = slider.values(&solid);
        let pressed = slider.values(&lens);
        let half = rest.mix(&pressed, 0.5);
        assert_eq!(half.thumb_cover().unwrap()[3], 128);
        let reverse = half.mix(&rest, 0.5);
        assert!(reverse.thumb_cover().unwrap()[3] > 128);
        let drawn = slider.apply(&solid, 0, &reverse);
        assert!(
            matches!(&drawn[0], Paint::Backdrop { clip, .. } if clip.bounds == [8.5, 9.5, 23.0, 21.0])
        );
        assert!(reverse.mix(&rest, 1.0).lens.is_none());
        assert!(pressed.thumb_cover().is_none());
    }

    #[test]
    fn eased_parts_resize_about_their_centres_and_never_move_the_thumb() {
        let slots = SliderPaint {
            slots: [Some(0), None, Some(1), Some(2), None],
            vertical: false,
        };
        let rest = vec![
            rect([0; 4], [10.0, 23.0, 100.0, 2.0], 1.0),
            rect([0, 0, 255, 255], [10.0, 23.0, 40.0, 2.0], 1.0),
            rect([255, 0, 0, 255], [50.0, 24.0, 0.0, 0.0], 0.0),
        ];
        let held = vec![
            rect([0; 4], [10.0, 21.0, 100.0, 6.0], 3.0),
            rect([0, 0, 255, 255], [10.0, 21.0, 40.0, 6.0], 3.0),
            rect([255, 0, 0, 255], [42.0, 16.0, 16.0, 16.0], 8.0),
        ];
        let half = slots.values(&rest).mix(&slots.values(&held), 0.5);
        let drawn = slots.apply(&rest, 0, &half);
        let Paint::Rect { bounds, radius, .. } = &drawn[0] else {
            panic!()
        };
        assert_eq!((*bounds, *radius), ([10.0, 22.0, 100.0, 4.0], 2.0));
        let Paint::Rect { bounds, radius, .. } = &drawn[2] else {
            panic!()
        };
        assert_eq!((*bounds, *radius), ([46.0, 20.0, 8.0, 8.0], 4.0));
        let parts = crate::animation::transition::TransitionDef::parts();
        assert!(parts.covers(crate::animation::transition::Property::Parts));
        assert!(!parts.covers(crate::animation::transition::Property::Background));
    }

    #[test]
    fn a_pressed_on_track_deepens_in_dark_whether_or_not_it_is_authored() {
        use lingxia_theme::Role;
        let palette = crate::theme::Palette::builtin(true);
        let record = |background: Option<&str>| {
            let fields: Vec<_> = background
                .map(|bg| {
                    (
                        field::TRACK_STYLE,
                        serde_json::json!([field::BACKGROUND, bg]),
                    )
                })
                .into_iter()
                .collect();
            crate::scene::test_prelude::node(crate::protocol::tag::SWITCH, None, "s", &fields)
        };
        let track = |background: Option<&str>, checked: bool| {
            let switch = Switch {
                right: 100.0,
                center: 20.0,
                checked,
                pressed: true,
                rtl: false,
                on: palette.role(Role::AccentSolid),
                on_pressed: palette.role(Role::AccentSolidPressed),
                off: palette.role(Role::Line),
                press_layer: [255, 255, 255, 51],
                shows_glass: true,
            };
            let mut commands = Vec::new();
            paint_switch(&switch, &record(background), &palette, &mut commands).unwrap();
            let fills: Vec<[u8; 4]> = commands
                .iter()
                .filter_map(|paint| match paint {
                    Paint::Rect { color, .. } => Some(*color),
                    _ => None,
                })
                .collect();
            fills
        };
        let deep = palette.role(Role::AccentSolidPressed);
        assert_eq!(track(None, true)[0], deep);
        // Liuli's `checked:track:bg-accent-solid`.
        let authored = track(Some("accent-solid"), true);
        assert_eq!(authored[0], deep);
        assert!(
            !authored.contains(&[255, 255, 255, 51]),
            "no lightening layer"
        );
        // Another colour mixes toward black.
        assert_eq!(track(Some("#00b050"), true)[0], [0, 151, 69, 255]);
        // Off, an opaque track deepens the same way in dark (the layer would lighten it)...
        let off = track(Some("#00b050"), false);
        assert_eq!(off[0], [0, 151, 69, 255]);
        assert!(!off.contains(&[255, 255, 255, 51]), "no lightening layer");
        // ...and only a translucent one takes the layer.
        assert!(track(Some("#00b05080"), false).contains(&[255, 255, 255, 51]));
    }

    #[test]
    fn a_track_keeps_its_colour_under_a_held_lens() {
        use lingxia_theme::Role;
        let fields = [(
            field::THUMB_STYLE,
            serde_json::json!([field::GLASS, "clear"]),
        )];
        let record =
            crate::scene::test_prelude::node(crate::protocol::tag::SWITCH, None, "s", &fields);
        for (high_contrast, role) in [(false, Role::AccentSolid), (true, Role::AccentSolidPressed)]
        {
            let palette = crate::theme::Palette::builtin_for(false, high_contrast);
            let switch = Switch {
                right: 100.0,
                center: 20.0,
                checked: true,
                pressed: true,
                rtl: false,
                on: palette.role(Role::AccentSolid),
                on_pressed: palette.role(Role::AccentSolidPressed),
                off: palette.role(Role::Line),
                press_layer: [255, 255, 255, 51],
                shows_glass: true,
            };
            let mut commands = Vec::new();
            paint_switch(&switch, &record, &palette, &mut commands).unwrap();
            let Paint::Rect { color, .. } = commands[0] else {
                panic!("the track is drawn first");
            };
            assert_eq!(color, palette.role(role), "high contrast {high_contrast}");
        }
    }

    #[test]
    fn a_pressed_on_switch_in_a_green_accent_deepens_in_light_and_dark() {
        use lingxia_theme::{Appearance, Prefs, Role};
        // What the CLI ships for a theme that is only this accent.
        let green = r##"{ "name": "green", "version": 1, "accent": { "seed": "#0f9d58", "derive": true } }"##;
        let pack = lingxia_theme::complete(serde_json::from_str(green).unwrap());
        // A track has no label: whatever its solid's label needs, pressed is darker.
        let luminance = |[r, g, b, _]: [u8; 4]| {
            0.2126 * f32::from(r) + 0.7152 * f32::from(g) + 0.0722 * f32::from(b)
        };
        for appearance in [Appearance::Light, Appearance::Dark] {
            let prefs = Prefs {
                appearance,
                ..Prefs::default()
            };
            let theme = lingxia_theme::resolve(&pack, &prefs).unwrap();
            let palette = crate::theme::Palette::from_theme(&theme);
            let pairs = serde_json::json!([field::BACKGROUND, "accent-solid"]);
            let record = crate::scene::test_prelude::node(
                crate::protocol::tag::SWITCH,
                None,
                "s",
                &[(field::TRACK_STYLE, pairs)],
            );
            let switch = Switch {
                right: 100.0,
                center: 20.0,
                checked: true,
                pressed: true,
                rtl: false,
                on: palette.role(Role::AccentSolid),
                on_pressed: palette.role(Role::AccentSolidPressed),
                off: palette.role(Role::Line),
                press_layer: [255, 255, 255, 51],
                shows_glass: true,
            };
            let mut commands = Vec::new();
            paint_switch(&switch, &record, &palette, &mut commands).unwrap();
            let pressed = commands
                .iter()
                .find_map(|paint| match paint {
                    Paint::Rect { color, .. } => Some(*color),
                    _ => None,
                })
                .unwrap();
            let on = palette.role(Role::AccentSolid);
            assert!(
                luminance(pressed) < luminance(on),
                "{appearance:?}: pressed {pressed:?} is not darker than {on:?}"
            );
        }
    }
}
