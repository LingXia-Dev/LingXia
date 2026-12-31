//! Value grammars shared by decode and layout: lengths, colors, bases and paint deltas.
use super::{
    FIELDS, FOCUS_PAINT_FIELDS, PART_FIELDS, SCALE_STEP_FIELDS, SCALED_FIELDS, SCALES,
    STATE_ADMISSION, STATES, field, limits, tag,
};
use serde_json::Value;

/// Largest callback handle a JS number represents exactly.
const MAX_HANDLE: u64 = 9_007_199_254_740_991;

/// A logical length, or a bounded percentage string such as `"50%"`.
pub(crate) fn length_or_percent(value: &Value, signed: bool) -> Option<(f32, bool)> {
    let percent = value.as_str().and_then(|v| v.strip_suffix('%'));
    let number = match percent {
        Some(text) => text.parse::<f64>().ok(),
        None => value.as_f64(),
    }?;
    let max = limits::STYLE_NUMBER as f64;
    let bound = if signed { -max } else { 0.0 };
    (number.is_finite() && (bound..=max).contains(&number))
        .then_some((number as f32, percent.is_some()))
}

pub(crate) fn flex_basis(value: &Value) -> Result<Option<(f32, bool)>, String> {
    if value.as_str() == Some("auto") {
        return Ok(None);
    }
    let percent = value.as_str().and_then(|v| v.strip_suffix('%'));
    let number = if let Some(text) = percent {
        if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
            return Err("VIEW_STYLE: invalid flex basis".into());
        }
        text.parse::<f64>().ok()
    } else {
        value.as_f64()
    };
    let number = number
        .filter(|v| v.is_finite() && (0.0..=limits::STYLE_NUMBER as f64).contains(v))
        .ok_or("VIEW_STYLE: invalid flex basis")?;
    Ok(Some((number as f32, percent.is_some())))
}

/// Decode and validate a node's `stateStyles` wire array `[stateId, [fieldId, val, ...], ...]`.
/// One state's style delta: the state bit and its `(field, value)` pairs.
pub(crate) type StateStyle = (usize, Vec<(usize, Value)>);

/// Validates every pair directly against `FOCUS_PAINT_FIELDS` and `check()` without re-parsing
/// JSON or fabricating a wire record.
pub(crate) fn state_styles(node_tag: usize, value: &Value) -> Result<Vec<StateStyle>, String> {
    let entries = value
        .as_array()
        .filter(|arr| {
            !arr.is_empty() && arr.len() <= 2 * STATES.len() && arr.len().is_multiple_of(2)
        })
        .ok_or("VIEW_STYLE: invalid state styles")?;
    let mut out = Vec::with_capacity(entries.len() / 2);
    for chunk in entries.as_chunks::<2>().0 {
        let state_id = index(&chunk[0])
            .filter(|id| *id < STATES.len())
            .ok_or("VIEW_STYLE: unknown state style")?;
        if let Some(allowed_tags) = STATE_ADMISSION[state_id]
            && !allowed_tags.contains(&node_tag)
        {
            return Err("VIEW_STYLE: state not allowed on this tag".into());
        }
        let pairs = chunk[1]
            .as_array()
            .filter(|p| {
                !p.is_empty()
                    && p.len() <= 2 * FOCUS_PAINT_FIELDS.len()
                    && p.len().is_multiple_of(2)
            })
            .ok_or("VIEW_STYLE: invalid state style pairs")?;
        let mut fields = Vec::with_capacity(pairs.len() / 2);
        for pair in pairs.as_chunks::<2>().0 {
            let id = index(&pair[0])
                .filter(|id| FOCUS_PAINT_FIELDS.contains(id))
                .ok_or("VIEW_STYLE: state supports paint properties only")?;
            check(node_tag, id, &pair[1])?;
            fields.push((id, pair[1].clone()));
        }
        fields.sort_unstable_by_key(|(id, _)| *id);
        if fields.windows(2).any(|w| w[0].0 == w[1].0) {
            return Err("VIEW_FIELD: duplicate".into());
        }
        out.push((state_id, fields));
    }
    out.sort_unstable_by_key(|(id, _)| *id);
    if out.windows(2).any(|w| w[0].0 == w[1].0) {
        return Err("VIEW_STYLE: duplicate state style".into());
    }
    Ok(out)
}

/// A slider part record: native `[field, value, …]` array over `PART_FIELDS`, sizes in plain points.
pub(crate) fn part_style(value: &Value) -> Result<Vec<(usize, Value)>, String> {
    let invalid = || "VIEW_STYLE: invalid slider part".to_string();
    let pairs = value
        .as_array()
        .filter(|p| p.len() <= 2 * PART_FIELDS.len() && p.len().is_multiple_of(2))
        .ok_or_else(invalid)?;
    let mut fields = Vec::with_capacity(pairs.len() / 2);
    for pair in pairs.as_chunks::<2>().0 {
        let id = index(&pair[0])
            .filter(|id| PART_FIELDS.contains(id))
            .ok_or_else(invalid)?;
        if matches!(id, field::WIDTH | field::HEIGHT)
            && !pair[1]
                .as_f64()
                .is_some_and(|v| (0.0..=1024.0).contains(&v))
        {
            return Err(invalid());
        }
        check(tag::VIEW, id, &pair[1])?;
        fields.push((id, pair[1].clone()));
    }
    fields.sort_unstable_by_key(|(id, _)| *id);
    if fields.windows(2).any(|w| w[0].0 == w[1].0) {
        return Err(invalid());
    }
    Ok(fields)
}

/// A wire color; default tokens resolve to their light value.
/// A fixed colour in any CSS form, as `lingxia_theme::parse_color` reads it.
pub fn color(value: &str) -> Result<[u8; 4], String> {
    match crate::theme::parse(value)? {
        lingxia_theme::Color::Rgba(rgba) => Ok(rgba.0),
        _ => Err("VIEW_COLOR: expected a fixed colour".into()),
    }
}

/// The `[x, y]` box fractions an image aligns to, bounded like CSS percentages.
pub(crate) fn image_position(value: &Value) -> Option<[f32; 2]> {
    let pair = value.as_array()?;
    if pair.len() != 2 {
        return None;
    }
    let x = pair[0].as_f64()? as f32;
    let y = pair[1].as_f64()? as f32;
    [x, y]
        .iter()
        .all(|v| v.is_finite() && v.abs() <= 16.0)
        .then_some([x, y])
}

/// A wire index, refused rather than truncated where `usize` is 32 bits.
pub(crate) fn index(value: &Value) -> Option<usize> {
    value.as_u64().and_then(|n| usize::try_from(n).ok())
}

fn handle(value: &Value) -> bool {
    value.as_u64().is_some_and(|v| v > 0 && v <= MAX_HANDLE)
}

fn ensure(valid: bool, error: &str) -> Result<(), String> {
    if valid { Ok(()) } else { Err(error.into()) }
}

fn finite_within(value: &Value, bound: f64) -> bool {
    value
        .as_f64()
        .is_some_and(|v| v.is_finite() && v.abs() <= bound)
}

fn flag(value: &Value) -> bool {
    value.as_u64().is_some_and(|v| v <= 1)
}

fn bounded_str(value: &Value, max: usize) -> bool {
    value.as_str().is_some_and(|s| s.len() <= max)
}

/// Checks one field value whose grammar needs no page state. The field is
/// already admitted on `tag`; page-budgeted and cross-record fields are
/// checked by the record walk.
pub(super) fn check(tag: usize, id: usize, value: &Value) -> Result<(), String> {
    if let Some(step) = value.as_array()
        && SCALE_STEP_FIELDS.contains(&id)
    {
        return scale_step(id, step).map(drop);
    }
    if let Some(options) = super::options(FIELDS[id].1) {
        let value = value
            .as_str()
            .filter(|v| options.contains(v))
            .ok_or("VIEW_STYLE: invalid style option")?;
        if id == field::DIRECTION
            && value == "auto"
            && !matches!(
                tag,
                tag::INPUT | tag::TEXTAREA | tag::TEXT | tag::SPAN | tag::LINK
            )
        {
            return Err("VIEW_PROP: dir=\"auto\" is for editors and text".into());
        }
        if id == field::KEYBOARD && matches!(value, "date" | "time" | "search") && tag != tag::INPUT
        {
            return Err("VIEW_INPUT: date, time and search fields need input".into());
        }
        return ensure(
            tag != tag::LIST
                || !((id == field::ALIGN && value != "stretch")
                    || (id == field::JUSTIFY && value != "start")),
            "VIEW_LIST: rows require stretch alignment and start justification",
        );
    }
    match id {
        field::FLEX_BASIS => flex_basis(value).map(drop),
        field::FONT_VARIANT_NUMERIC => ensure(
            value.as_str().is_some_and(|text| {
                text == "normal"
                    || (text.len() <= 128
                        && text.split(' ').all(|keyword| {
                            matches!(
                                keyword,
                                "ordinal"
                                    | "slashed-zero"
                                    | "lining-nums"
                                    | "oldstyle-nums"
                                    | "proportional-nums"
                                    | "tabular-nums"
                                    | "diagonal-fractions"
                                    | "stacked-fractions"
                            )
                        }))
            }),
            "VIEW_STYLE: invalid font-variant-numeric",
        ),
        field::GRID_TEMPLATE_COLUMNS | field::GRID_TEMPLATE_ROWS => {
            crate::layout::grid::template(value.as_str().ok_or("VIEW_GRID: expected track list")?)
                .map(drop)
        }
        field::GRID_AUTO_COLUMNS | field::GRID_AUTO_ROWS => crate::layout::grid::auto_tracks(
            value.as_str().ok_or("VIEW_GRID: expected track list")?,
        )
        .map(drop),
        field::GRID_COLUMN | field::GRID_ROW => {
            crate::layout::grid::placement(value.as_str().ok_or("VIEW_GRID: expected line")?)
                .map(drop)
        }
        field::ORDER => ensure(
            value.as_i64().is_some_and(|v| v.abs() <= 10_000),
            "VIEW_STYLE: invalid order",
        ),
        field::HEADING_LEVEL => ensure(
            value.as_u64().is_some_and(|v| (1..=6).contains(&v)),
            "VIEW_PROP: headingLevel must be 1..6",
        ),
        field::ARIA_LEVEL => ensure(
            value.as_u64().is_some_and(|v| (1..=32).contains(&v)),
            "VIEW_PROP: aria-level must be 1..32",
        ),
        field::TAB_INDEX => ensure(value.as_i64() == Some(-1), "VIEW_PROP: tabIndex must be -1"),
        field::MAX_TEXT_SCALE => ensure(
            value
                .as_f64()
                .is_some_and(|v| v.is_finite() && (1.0..=10.0).contains(&v)),
            "VIEW_STYLE: invalid maxTextScale",
        ),
        field::ARIA_PRESSED
        | field::ARIA_SELECTED
        | field::ARIA_EXPANDED
        | field::ARIA_BUSY
        | field::ARIA_INVALID
        | field::ARIA_REQUIRED
        | field::ARIA_CHECKED => ensure(flag(value), "VIEW_PROP: invalid aria state"),
        field::ARIA_VALUE_NOW | field::ARIA_VALUE_MIN | field::ARIA_VALUE_MAX => ensure(
            value.as_f64().is_some_and(f64::is_finite),
            "VIEW_PROP: invalid aria value",
        ),
        field::ARIA_VALUE_TEXT => ensure(
            value.as_str().is_some_and(|text| text.len() <= 4096),
            "VIEW_PROP: invalid aria-valuetext",
        ),
        field::PAGE_TITLE => ensure(bounded_str(value, 4096), "VIEW_PROP: invalid page title"),
        // Dev builds: where an element was written and the components it is in.
        field::SOURCE_LOCATION => ensure(
            bounded_str(value, 4096),
            "VIEW_PROP: invalid sourceLocation",
        ),
        field::ARIA_HIDDEN => ensure(value.as_u64() == Some(1), "VIEW_PROP: invalid aria-hidden"),
        field::TRANSITION => transition(value),
        field::ASPECT_RATIO => ensure(
            value
                .as_f64()
                .is_some_and(|v| v.is_finite() && v > 0.0 && v <= 10000.0),
            "VIEW_STYLE: invalid aspect ratio",
        ),
        field::WIDTH_CH | field::MIN_WIDTH_CH | field::MAX_WIDTH_CH => ensure(
            value
                .as_f64()
                .is_some_and(|v| v.is_finite() && (0.0..=4096.0).contains(&v)),
            "VIEW_STYLE: invalid ch length",
        ),
        field::TRANSFORM => crate::scene::transform::StaticTransform::parse(value).map(drop),
        field::STATE_STYLES => state_styles(tag, value).map(drop),
        field::FONT_FAMILY => ensure(
            value.as_str().is_some_and(|family| {
                let mut parts: Vec<&str> = family.split(',').collect();
                let generic = parts.pop().unwrap_or_default();
                super::options("font-family").is_some_and(|generics| generics.contains(&generic))
                    && parts.len() <= 4
                    && parts.iter().all(|name| {
                        (1..=64).contains(&name.len()) && !name.chars().any(char::is_control)
                    })
            }),
            "VIEW_STYLE: invalid font family",
        ),
        field::FONT_STYLE => ensure(
            value
                .as_str()
                .and_then(crate::text::style::Slant::parse)
                .is_some(),
            "VIEW_STYLE: invalid font style",
        ),
        field::FONT_STRETCH => ensure(
            value
                .as_f64()
                .is_some_and(|percent| (50.0..=200.0).contains(&percent)),
            "VIEW_STYLE: font stretch is 50 to 200 percent",
        ),
        field::MASK_IMAGE => crate::scene::mask::parse(value).map(drop),
        field::DATA_ATTRIBUTES => ensure(
            value.as_object().is_some_and(|map| {
                map.len() <= 16
                    && map.iter().all(|(name, value)| {
                        name.len() <= 64
                            && value.as_str().is_some_and(|v| v.len() <= 1024)
                            && name.bytes().next().is_some_and(|b| b.is_ascii_lowercase())
                            && name
                                .bytes()
                                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
                    })
            }),
            "VIEW_PROP: invalid data-* attributes",
        ),
        field::VECTOR_SOURCE => {
            ensure(
                value.is_object(),
                "VIEW_VECTOR: source requires vector node",
            )?;
            let bytes = serde_json::to_string(value).map_or(usize::MAX, |s| s.len());
            if bytes > limits::VECTOR_SOURCE_BYTES {
                return Err(format!(
                    "VIEW_VECTOR: a <vector> source takes {bytes} bytes of JSON, past {}; simplify \
                     its paths or draw it as an <image>",
                    limits::VECTOR_SOURCE_BYTES
                ));
            }
            Ok(())
        }
        field::CANVAS_DRAWING => ensure(
            value
                .as_u64()
                .is_some_and(|id| (1..=MAX_HANDLE).contains(&id)),
            "VIEW_CANVAS: expected the id of a useCanvas handle",
        ),
        field::SUBMIT_ON_ENTER => ensure(flag(value), "VIEW_INPUT: invalid submitOnEnter"),
        field::HEIGHT_AUTO => ensure(
            value.as_u64() == Some(1),
            "VIEW_STYLE: invalid automatic height",
        ),
        field::RING => crate::scene::ring::Ring::parse(value).map(drop),
        field::BOX_SHADOW => crate::scene::shadow::BoxShadow::parse(value).map(drop),
        field::BACKGROUND_GRADIENT => {
            crate::scene::gradient::BackgroundGradient::parse(value).map(drop)
        }
        field::LETTER_SPACING => ensure(
            finite_within(value, 1024.0),
            "VIEW_STYLE: invalid letter spacing",
        ),
        field::TEXT_LINES => ensure(
            value.as_u64().is_some_and(|v| (1..=1024).contains(&v)),
            "VIEW_TEXT: lines must be an integer between 1 and 1024 on text",
        ),
        field::ON_SLIDER_CHANGE => ensure(handle(value), "VIEW_SLIDER: invalid callback"),
        field::SLIDER_VALUE
        | field::SLIDER_MIN
        | field::SLIDER_MAX
        | field::SLIDER_STEP
        | field::SLIDER_SECONDARY
        | field::SLIDER_OTHER => ensure(finite_within(value, 1e9), "VIEW_SLIDER: invalid number"),
        field::IMAGE_RETRY_KEY => ensure(
            value
                .as_str()
                .is_some_and(|s| s.len() <= 256 && !s.contains('\0')),
            "VIEW_IMAGE: invalid retry key",
        ),
        field::ON_IMAGE_LOAD | field::ON_IMAGE_ERROR => {
            ensure(handle(value), "VIEW_IMAGE: invalid callback")
        }
        field::IMAGE_ALT => ensure(
            value.as_str().is_some_and(|s| {
                s.len() <= 1024 && !s.contains('\0') && (s.is_empty() || !s.trim().is_empty())
            }),
            "VIEW_IMAGE: invalid alternative text",
        ),
        // An authored child slot ("2", "0.1"): identity survives conditional siblings.
        field::CHILD_SLOT => ensure(
            value.as_str().is_some_and(|slot| {
                !slot.is_empty()
                    && slot.len() <= 64
                    && slot
                        .split('.')
                        .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
            }),
            "VIEW_FIELD: invalid child slot",
        ),
        field::ARIA_LABEL => {
            if tag == tag::WEBVIEW && value.as_str().is_none_or(|s| s.trim().is_empty()) {
                return Err("VIEW_WEBVIEW: aria-label is required".into());
            }
            ensure(
                value.as_str().is_some_and(|s| {
                    s.len() <= 1024
                        && !s.contains('\0')
                        && !(matches!(
                            tag,
                            tag::BUTTON | tag::CHECKBOX | tag::SWITCH | tag::WEBVIEW
                        ) && s.trim().is_empty())
                }),
                "VIEW_PROP: invalid accessibility label",
            )
        }
        field::CHECKED => ensure(flag(value), "VIEW_CHECK: invalid flag or handle"),
        field::ON_CHECKED_CHANGE => ensure(handle(value), "VIEW_CHECK: invalid flag or handle"),
        field::INPUT_VALUE | field::PLACEHOLDER | field::DISPLAY_VALUE | field::SIZE_TEXT => {
            ensure(
                bounded_str(value, crate::text::input::MAX_TEXT_BYTES),
                "VIEW_INPUT: invalid text",
            )
        }
        field::SECURE | field::AUTO_FOCUS | field::SPELL_CHECK | field::READ_ONLY => {
            ensure(flag(value), "VIEW_INPUT: invalid flag")
        }
        field::SELECT_OPTIONS => ensure(
            value.as_array().is_some_and(|options| {
                (1..=limits::SELECT_OPTIONS).contains(&options.len())
                    && options.iter().all(|option| {
                        option["value"].as_str().is_some_and(|v| !v.is_empty())
                            && option["label"].is_string()
                            && (option.get("group").is_none()
                                || option["group"].as_str().is_some_and(|g| {
                                    // The picker names a group by it, as an `aria-label`.
                                    !g.trim().is_empty() && g.len() <= 1024 && !g.contains('\0')
                                }))
                    })
                    && groups_together(options)
            }),
            "VIEW_SELECT: invalid options",
        ),
        field::ON_SELECT => ensure(handle(value), "VIEW_SELECT: invalid handle"),
        field::DISABLED_DAYS => ensure(
            value.as_object().is_some_and(|days| {
                days.keys().all(|key| key == "weekdays" || key == "dates")
                    && days.get("weekdays").is_none_or(|weekdays| {
                        weekdays.as_array().is_some_and(|weekdays| {
                            weekdays.len() <= 7
                                && weekdays.iter().all(|day| {
                                    day.as_u64().is_some_and(|day| (1..=7).contains(&day))
                                })
                        })
                    })
                    && days.get("dates").is_none_or(|dates| {
                        dates.as_array().is_some_and(|dates| {
                            dates.len() <= 366
                                && dates.iter().all(|date| {
                                    date.as_str().is_some_and(|date| {
                                        crate::interaction::input_rules::iso(date, "date")
                                    })
                                })
                        })
                    })
            }),
            "VIEW_INPUT: invalid disabledDays",
        ),
        field::ROWS | field::MAX_ROWS => ensure(
            value.as_u64().is_some_and(|v| (1..=100).contains(&v)),
            "VIEW_INPUT: rows and maxRows must be 1..100",
        ),
        // `[request, start, end]`: a counter and a UTF-16 range; a fourth `1` says the value that
        // comes with it is the page's own edit (`replaceRange`), one undo step.
        field::SELECTION_REQUEST => ensure(
            value.as_array().is_some_and(|parts| {
                (parts.len() == 3 || (parts.len() == 4 && parts[3] == 1))
                    && parts[..3]
                        .iter()
                        .all(|v| v.as_u64().is_some_and(|v| v <= MAX_HANDLE))
                    && parts[1].as_u64() <= parts[2].as_u64()
            }),
            "VIEW_INPUT: invalid selection request",
        ),
        // `[start, end]`: UTF-16 offsets into the editor's value; `decode` checks the value.
        field::SHORTHAND => ensure(
            value.as_array().is_some_and(|parts| {
                parts.len() == 2
                    && parts
                        .iter()
                        .all(|v| v.as_u64().is_some_and(|v| v <= u32::MAX as u64))
                    && parts[0].as_u64() <= parts[1].as_u64()
            }),
            "VIEW_FIELD: invalid shorthand group",
        ),
        field::FOCUS_REQUEST | field::PICKER_REQUEST => ensure(
            value.as_u64().is_some_and(|v| v <= MAX_HANDLE),
            "VIEW_INPUT: invalid focus or picker request",
        ),
        field::ALIGN_SAFE => ensure(
            value.as_u64().is_some_and(|v| (1..=63).contains(&v)),
            "VIEW_STYLE: invalid safe alignment",
        ),
        field::CLOSE_AFTER_MS => ensure(
            value.as_u64().is_some_and(|v| (1..=60_000).contains(&v)),
            "VIEW_PROP: closeAfterMs must be 1..60000 ms",
        ),
        // `{open?, close?}`: a half left out keeps the host's default.
        field::INTEREST_DELAY => ensure(
            value.as_object().is_some_and(|delay| {
                !delay.is_empty()
                    && delay.iter().all(|(key, ms)| {
                        matches!(key.as_str(), "open" | "close")
                            && ms.as_u64().is_some_and(|ms| ms <= 10_000)
                    })
            }),
            "VIEW_PROP: openDelayMs and closeDelayMs must be 0..10000 ms",
        ),
        field::MAX_LENGTH => ensure(
            value.as_u64().is_some_and(|v| (1..=65536).contains(&v)),
            "VIEW_INPUT: maxLength must be 1..65536",
        ),
        field::INPUT_STEP => ensure(
            value
                .as_f64()
                .is_some_and(|v| v.is_finite() && v > 0.0 && v <= 1e15),
            "VIEW_INPUT: invalid step",
        ),
        field::INPUT_MIN | field::INPUT_MAX => ensure(
            finite_within(value, 1e15)
                || value.as_str().is_some_and(|text| {
                    crate::interaction::input_rules::iso(text, "date")
                        || crate::interaction::input_rules::iso(text, "time")
                }),
            "VIEW_INPUT: invalid min or max",
        ),
        field::ON_INPUT | field::ON_SUBMIT | field::ON_KEY_DOWN | field::ON_HELD_SPACE => {
            ensure(handle(value), "VIEW_INPUT: invalid callback")
        }
        field::IMAGE_SRC | field::IMAGE_PLACEHOLDER => ensure(
            value.as_str().is_some_and(|s| {
                !s.is_empty() && s.len() <= limits::SOURCE_BYTES && !s.contains('\0')
            }),
            "VIEW_IMAGE: invalid source",
        ),
        field::VIDEO_PLAYER => ensure(
            value.as_str().is_some_and(|s| {
                (s.starts_with("name:") || s.starts_with("el:")) && s.len() <= 4096
            }),
            "VIEW_VIDEO: invalid player",
        ),
        field::VIDEO_POSTER => ensure(
            value.as_str().is_some_and(|s| {
                !s.is_empty() && s.len() <= limits::SOURCE_BYTES && !s.contains('\0')
            }),
            "VIEW_VIDEO: invalid poster",
        ),
        field::VIDEO_PAUSED | field::VIDEO_MUTED | field::VIDEO_LOOP => {
            ensure(flag(value), "VIEW_VIDEO: invalid flag")
        }
        field::ON_VIDEO_EVENT => ensure(handle(value), "VIEW_VIDEO: invalid handle"),
        field::VIDEO_SOURCES => ensure(
            crate::scene::video::variants(value).is_some(),
            "VIEW_VIDEO: invalid sources",
        ),
        field::VIDEO_SRC => ensure(
            value.as_str().is_some_and(|s| {
                !s.is_empty() && s.len() <= limits::SOURCE_BYTES && !s.contains('\0')
            }),
            "VIEW_VIDEO: invalid source",
        ),
        field::WEB_SRC => ensure(
            value.as_str().is_some_and(|s| {
                !s.is_empty() && s.len() <= limits::SOURCE_BYTES && !s.contains('\0')
            }),
            "VIEW_WEBVIEW: invalid source",
        ),
        field::WEB_SESSION => ensure(
            value.as_str().is_some_and(|s| {
                (s.starts_with("name:") || s.starts_with("el:")) && s.len() <= 4096
            }),
            "VIEW_WEBVIEW: invalid session",
        ),
        field::ON_WEB_EVENT => ensure(handle(value), "VIEW_WEBVIEW: invalid handle"),
        field::IMAGE_FIT => ensure(
            matches!(value.as_str(), Some("cover" | "contain" | "fill")),
            "VIEW_IMAGE: invalid fit",
        ),
        field::IMAGE_POSITION => ensure(
            image_position(value).is_some(),
            "VIEW_IMAGE: invalid position",
        ),
        field::LIST_COUNT => ensure(
            value
                .as_u64()
                .is_some_and(|n| n <= crate::layout::list::MAX_ROWS as u64),
            "VIEW_LIST: invalid count",
        ),
        field::LIST_LEADING | field::LIST_TRAILING => {
            ensure(list_extent(value), "VIEW_LIST: invalid extent")
        }
        field::LIST_GAPS => ensure(
            value
                .as_array()
                .is_some_and(|gaps| gaps.iter().all(list_extent)),
            "VIEW_LIST: invalid extent",
        ),
        field::LIST_ANCHOR => list_anchor(value),
        field::LIST_SCROLL => list_scroll(value),
        field::SNAP_INDEX => ensure(
            value.as_u64().is_some_and(|index| index < 4096),
            "VIEW_PROP: invalid snap index",
        ),
        field::ON_CLICK
        | field::ON_DRAG_EVENT
        | field::ON_SNAP_CHANGE
        | field::ON_POINTER_ENTER
        | field::ON_POINTER_LEAVE
        | field::ON_LAYOUT
        | field::ON_POINTER
        | field::ON_CONTEXT_MENU
        | field::ON_PAGE
        | field::ON_FOCUS
        | field::ON_BLUR
        | field::ON_SLIDER_PRESS => ensure(handle(value), "VIEW_PROP: invalid handle or flag"),
        field::KEY_MAP => ensure(
            value.as_str().is_some_and(|keys| {
                !keys.is_empty()
                    && keys.len() <= 1024
                    && keys
                        .split(' ')
                        .all(|key| crate::interaction::view::Key::from_editor_name(key).is_some())
            }),
            "VIEW_INPUT: invalid key map",
        ),
        field::ELEMENT_ID
        | field::INTEREST_FOR
        | field::ARIA_ACTIVE_DESCENDANT
        | field::ARIA_ACTIONS
        | field::ARIA_DESCRIBED_BY => element_ids(
            value,
            if matches!(
                id,
                field::ELEMENT_ID | field::INTEREST_FOR | field::ARIA_ACTIVE_DESCENDANT
            ) {
                1
            } else {
                8
            },
        ),
        field::DRAG => ensure(drag(value), "VIEW_PROP: invalid drag"),
        // 1 takes close requests (Escape, back); 2 takes none: a manual popover that did not opt in.
        field::TOP_LAYER => ensure(
            matches!(value.as_u64(), Some(1 | 2)),
            "VIEW_FIELD: invalid top layer",
        ),
        field::Z_INDEX => ensure(
            value.as_i64().is_some_and(|v| v.abs() <= 10_000),
            "VIEW_STYLE: invalid z-index",
        ),
        field::COLOR
        | field::BACKGROUND
        | field::BORDER_COLOR
        | field::PLACEHOLDER_COLOR
        | field::GLASS_TINT
        | field::TEXT_DECORATION_COLOR => {
            let value = value.as_str().ok_or("VIEW_STYLE: expected color")?;
            if value != "currentColor" {
                crate::theme::parse(value)?;
            }
            Ok(())
        }
        _ => match FIELDS[id].1 {
            "dimension-percent" => ensure(
                value
                    .as_f64()
                    .is_some_and(|v| v.is_finite() && (0.0..=16384.0).contains(&v)),
                "VIEW_STYLE: invalid percentage",
            ),
            "margin" => ensure(
                value.as_str() == Some("auto") || finite_within(value, 16384.0),
                "VIEW_STYLE: invalid margin",
            ),
            "inset" => ensure(
                length_or_percent(value, true).is_some()
                    || value.as_str() == Some(crate::scene::anchor::ANCHOR_CENTER),
                "VIEW_STYLE: invalid inset",
            ),
            "state-styles" => state_styles(tag, value).map(drop),
            "part-style" => part_style(value).map(drop),
            // Where an unbound control starts: checked (0 or 1), a number, or an option's value.
            "default-value" => ensure(
                value.is_boolean()
                    || value
                        .as_f64()
                        .is_some_and(|v| v.is_finite() && v.abs() <= 1e9)
                    || value.as_str().is_some_and(|s| s.len() <= 4096),
                "VIEW_PROP: invalid default value",
            ),
            "number" => number(id, value),
            // A field of a common kind needs no arm of its own above.
            "flag" => ensure(flag(value), "VIEW_PROP: invalid handle or flag"),
            "handle" => ensure(handle(value), "VIEW_PROP: invalid handle or flag"),
            "element-id" => element_ids(value, 1),
            "element-ids" => element_ids(value, 8),
            // A popover's anchor: a node's native identity, or a CSS anchor name (`--…`).
            "anchor" => ensure(
                value.as_str().is_some_and(|s| {
                    (s.starts_with('/') || (s.starts_with("--") && s.len() > 2)) && s.len() <= 4096
                }) && (id != field::ANCHOR_NAME
                    || value.as_str().is_some_and(|s| s.starts_with("--"))),
                "VIEW_FIELD: invalid anchor",
            ),
            other => Err(format!(
                "VIEW_FIELD: unhandled field `{}` (kind `{other}`)",
                FIELDS[id].0
            )),
        },
    }
}

/// A `[slot, times, plus]` reference on field `id`: the slot's family must list the field.
pub(crate) fn scale_step(id: usize, step: &[Value]) -> Result<(usize, f64, f64), String> {
    let name = FIELDS[id].0;
    let finite = |v: &Value| v.as_f64().filter(|v| v.is_finite());
    let slot = step.first().and_then(index);
    let (Some(slot), Some(times), Some(plus), 3) = (
        slot.filter(|s| *s < SCALES.len()),
        step.get(1).and_then(finite),
        step.get(2).and_then(finite),
        step.len(),
    ) else {
        let slot = step
            .first()
            .map_or_else(|| "nothing".into(), Value::to_string);
        return Err(format!("VIEW_SCALE: {name} does not take {slot}"));
    };
    // An `em` step is resolved at layout, past `check`: hold its numbers to the same bound.
    let bound = crate::protocol::limits::STYLE_NUMBER as f64;
    if times.abs() > bound || plus.abs() > bound {
        return Err(format!(
            "VIEW_STYLE_VALUE: {name} takes a theme step whose multiplier and offset stay within \
             ±{bound}, not {times} and {plus}"
        ));
    }
    let family = SCALES[slot].1;
    if !SCALED_FIELDS
        .iter()
        .any(|(listed, ids)| *listed == family && ids.contains(&id))
    {
        return Err(format!(
            "VIEW_SCALE: {name} does not take {}",
            SCALES[slot].0
        ));
    }
    // Every slot's value is positive, so this one can only land below 0.
    let signed = id == field::LETTER_SPACING || matches!(FIELDS[id].1, "margin" | "inset");
    if !signed && times < 0.0 && plus <= 0.0 {
        return Err(format!("VIEW_STYLE: {name} resolves below 0"));
    }
    Ok((slot, times, plus))
}

/// A motion reference inside a transition: the runtime writes only `[slot, 1, 0]`.
fn motion_step(value: Option<&Value>, family: &str) -> bool {
    value
        .and_then(Value::as_array)
        .is_some_and(|step| match step.as_slice() {
            [slot, times, plus] => {
                index(slot)
                    .and_then(|s| SCALES.get(s))
                    .is_some_and(|(_, listed, _)| *listed == family)
                    && times.as_f64() == Some(1.0)
                    && plus.as_f64() == Some(0.0)
            }
            _ => false,
        })
}

fn element_ids(value: &Value, max: usize) -> Result<(), String> {
    ensure(
        value.as_str().is_some_and(|ids| {
            (1..=max).contains(&ids.split(' ').count())
                && ids.split(' ').all(|id| (1..=256).contains(&id.len()))
        }),
        "VIEW_PROP: invalid element id",
    )
}

fn number(id: usize, value: &Value) -> Result<(), String> {
    let value = value
        .as_f64()
        .filter(|v| v.is_finite() && *v >= 0.0 && *v <= 16384.0)
        .ok_or("VIEW_STYLE: invalid length")?;
    if id == field::FONT_SIZE && value == 0.0 {
        return Err("VIEW_STYLE: font size must be positive".into());
    }
    if id == field::SPOTLIGHT && value > 64.0 {
        return Err("VIEW_PROP: spotlight takes 0..64 points".into());
    }
    if (matches!(id, field::BACKDROP_BLUR | field::FILTER_BLUR) && value > 64.0)
        || (id == field::BACKDROP_SATURATION && value > 16.0)
    {
        return Err("VIEW_STYLE: invalid backdrop filter".into());
    }
    if id == field::OPACITY && value > 1.0 {
        return Err("VIEW_STYLE: opacity must be between 0 and 1".into());
    }
    if id == field::FONT_WEIGHT && !(1.0..=1000.0).contains(&value) {
        return Err("VIEW_STYLE: font weight must be between 1 and 1000".into());
    }
    Ok(())
}

/// `{properties, durationMs, delayMs, easing}` with schema-bounded times.
fn transition(value: &Value) -> Result<(), String> {
    let invalid = || "VIEW_TRANSITION: invalid transition".to_string();
    let object = value.as_object().ok_or_else(invalid)?;
    let allowed = super::options("transition-property").unwrap_or_default();
    let time = |key: &str, minimum: f64| {
        object
            .get(key)
            .and_then(Value::as_f64)
            .is_some_and(|ms| ms.is_finite() && ms >= minimum && ms <= limits::TRANSITION_MS as f64)
    };
    let properties = object
        .get("properties")
        .and_then(Value::as_array)
        .ok_or_else(invalid)?;
    let names: std::collections::HashSet<_> = properties.iter().filter_map(Value::as_str).collect();
    let easing = match object.get("easing") {
        step @ Some(Value::Array(points)) if points.len() == 3 => motion_step(step, "ease"),
        Some(Value::String(name)) => matches!(name.as_str(), "linear" | "step-end"),
        Some(Value::Array(points)) => {
            points.len() == 4
                && points
                    .iter()
                    .all(|p| p.as_f64().is_some_and(f64::is_finite))
        }
        // `ease-spring*`: a bounce, as the runtime lowers it.
        Some(Value::Object(spring)) => {
            spring.len() == 1
                && spring
                    .get("spring")
                    .and_then(Value::as_f64)
                    .is_some_and(|bounce| (0.0..=0.9).contains(&bounce))
        }
        _ => false,
    };
    ensure(
        object.len() == 4
            && !properties.is_empty()
            && names.len() == properties.len()
            && names.iter().all(|name| allowed.contains(name))
            && (time("durationMs", f64::MIN_POSITIVE)
                || motion_step(object.get("durationMs"), "duration"))
            && time("delayMs", 0.0)
            && easing,
        "VIEW_TRANSITION: invalid transition",
    )
}

fn list_extent(value: &Value) -> bool {
    value
        .as_f64()
        .is_some_and(|v| v.is_finite() && (0.0..=1_638_400_000.0).contains(&v))
}

fn list_anchor(value: &Value) -> Result<(), String> {
    if value != "end" {
        let object = value.as_object().ok_or("VIEW_LIST: invalid anchor")?;
        if object
            .keys()
            .any(|k| !matches!(k.as_str(), "index" | "align" | "seq" | "durationMs"))
            || object.get("index").and_then(Value::as_u64).is_none()
            || !matches!(
                object.get("align").and_then(Value::as_str),
                Some("start" | "end")
            )
            || object.get("seq").is_some_and(|v| v.as_u64().is_none())
            || object
                .get("durationMs")
                .is_some_and(|v| v.as_f64().is_none_or(|d| !(0.0..=60000.0).contains(&d)))
        {
            return Err("VIEW_LIST: invalid anchor".into());
        }
    }
    Ok(())
}

/// A handle's request: `{seq, end: true}` or `{seq, index, align}`, with an optional `durationMs`.
fn list_scroll(value: &Value) -> Result<(), String> {
    let object = value
        .as_object()
        .ok_or("VIEW_LIST: invalid scroll request")?;
    let to_end = object.get("end") == Some(&Value::Bool(true));
    let fits = |key: &str| match key {
        "seq" | "durationMs" => true,
        "end" => to_end,
        "index" | "align" => !to_end,
        _ => false,
    };
    if !object.keys().all(|key| fits(key))
        || object.get("seq").and_then(Value::as_u64).is_none()
        || (!to_end
            && (object.get("index").and_then(Value::as_u64).is_none()
                || !matches!(
                    object.get("align").and_then(Value::as_str),
                    Some("start" | "end")
                )))
        || object
            .get("durationMs")
            .is_some_and(|v| v.as_f64().is_none_or(|d| !(0.0..=60000.0).contains(&d)))
    {
        return Err("VIEW_LIST: invalid scroll request".into());
    }
    Ok(())
}

/// `{axis: "x"|"y", points: [px | "n%"], index}` with 1..dragSnapPoints points.
fn drag(value: &Value) -> bool {
    if !value.is_object() {
        return false;
    }
    let points = value["points"].as_array();
    matches!(value["axis"].as_str(), Some("x" | "y"))
        && points.is_some_and(|points| {
            (1..=limits::DRAG_SNAP_POINTS).contains(&points.len())
                && points.iter().all(|point| match point {
                    Value::String(text) => text
                        .strip_suffix('%')
                        .and_then(|n| n.parse::<f64>().ok())
                        .is_some_and(|n| n.is_finite() && n.abs() <= 1000.0),
                    other => other
                        .as_f64()
                        .is_some_and(|n| n.is_finite() && n.abs() <= 16384.0),
                })
        })
        && value["index"]
            .as_u64()
            .and_then(|at| usize::try_from(at).ok())
            .is_some_and(|at| points.is_some_and(|points| at < points.len()))
        && (value["release"].is_null()
            || crate::animation::transition::TransitionDef::decode_release(&value["release"])
                .is_ok())
}

/// A select's groups each come as one run: a group that ended, even at an ungrouped option, does
/// not start again.
fn groups_together(options: &[Value]) -> bool {
    let mut ended: Vec<&str> = Vec::new();
    let mut current: Option<&str> = None;
    options.iter().all(|option| {
        let group = option["group"].as_str();
        if group != current {
            ended.extend(current);
            if group.is_some_and(|g| ended.contains(&g)) {
                return false;
            }
            current = group;
        }
        true
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    #[test]
    fn a_select_group_is_one_run() {
        let run = |groups: &[Option<&str>]| {
            let options: Vec<_> = groups
                .iter()
                .map(|group| match group {
                    Some(group) => json!({"value": "v", "label": "l", "group": group}),
                    None => json!({"value": "v", "label": "l"}),
                })
                .collect();
            super::groups_together(&options)
        };
        assert!(run(&[None, Some("a"), Some("a"), Some("b"), None, None]));
        assert!(!run(&[Some("a"), Some("b"), Some("a")]));
        assert!(!run(&[Some("a"), None, Some("a")]));
    }
}
