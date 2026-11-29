//! Computed, inherited text style per record, in author units.
use crate::protocol::{Record, field, tag};
use parley::Alignment;

/// A family as the wire names it: a generic, or a declared face with a generic fallback.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Family {
    Sans,
    Mono,
    Serif,
    /// A face the page declared with `@font-face`; drawn in the generic until it loads.
    Named(std::sync::Arc<str>, Box<Family>),
}

impl Family {
    /// `sans`, `mono`, `serif`, or `Name,generic` for a declared face.
    pub(crate) fn parse(source: &str) -> Self {
        match source {
            "mono" => Self::Mono,
            "serif" => Self::Serif,
            "sans" => Self::Sans,
            named => match named.rsplit_once(',') {
                Some((name, generic)) => Self::Named(name.into(), Box::new(Self::parse(generic))),
                None => Self::Named(named.into(), Box::new(Self::Sans)),
            },
        }
    }

    pub(crate) fn generic(&self) -> parley::style::GenericFamily {
        use parley::style::GenericFamily;
        match self {
            Self::Sans => GenericFamily::SansSerif,
            Self::Mono => GenericFamily::Monospace,
            Self::Serif => GenericFamily::Serif,
            Self::Named(_, fallback) => fallback.generic(),
        }
    }
}

#[derive(Clone)]
pub(crate) struct TextStyle {
    pub(crate) size: f32,
    pub(crate) max_text_scale: Option<f32>,
    pub(crate) family: Family,
    pub(crate) italic: bool,
    pub(crate) weight: f32,
    pub(crate) line_height: Option<f32>,
    pub(crate) letter_spacing: f32,
    pub(crate) color: String,
    pub(crate) align: Alignment,
    pub(crate) word_break: u8,
    pub(crate) overflow_wrap: u8,
    /// The ancestor whose decoration this record's glyphs carry, and its line.
    pub(crate) decoration: Option<(usize, Decoration)>,
    pub(crate) transform: Transform,
    pub(crate) nowrap: bool,
    pub(crate) collapse: Collapse,
    /// The paragraph base direction; `start`/`end` alignment follows it.
    pub(crate) rtl: bool,
    /// Explicit `dir` authored on this node (`auto`, `ltr`, `rtl`), isolated during shaping.
    pub(crate) run_dir: RunDirection,
    /// `user-select`: 0 none, 1 text, 2 all; inherited.
    pub(crate) select: u8,
    /// OpenType feature settings in CSS source form; empty for `normal`.
    pub(crate) features: String,
}

/// Authored `dir` on a text or inline run, isolating it from surrounding bidi order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) enum RunDirection {
    #[default]
    Inherit,
    Auto,
    Ltr,
    Rtl,
}

impl RunDirection {
    pub(crate) fn isolate_open(self) -> Option<char> {
        match self {
            Self::Inherit => None,
            Self::Auto => Some('\u{2068}'), // FSI
            Self::Ltr => Some('\u{2066}'),  // LRI
            Self::Rtl => Some('\u{2067}'),  // RLI
        }
    }
}

/// How CSS `white-space` folds authored whitespace before shaping.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Collapse {
    /// `normal`, `nowrap`: every whitespace run is one space.
    All,
    /// `pre-line`: spaces and tabs collapse; newlines break.
    Spaces,
    /// `pre`, `pre-wrap`: authored whitespace is kept.
    None,
}

impl Collapse {
    pub(crate) fn apply(self, text: &str) -> String {
        if self == Self::None {
            return text.to_owned();
        }
        let mut out = String::with_capacity(text.len());
        let mut pending = false;
        for c in text.chars() {
            let newline = matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}');
            if newline && self == Self::Spaces {
                // Spaces around a preserved break are dropped, as in CSS.
                pending = false;
                out.truncate(out.trim_end_matches([' ', '\t']).len());
                out.push('\n');
            } else if collapsible(c) {
                pending = !out.is_empty() && !out.ends_with('\n');
            } else {
                if pending {
                    out.push(' ');
                }
                pending = false;
                out.push(c);
            }
        }
        out
    }
}

/// OpenType features for CSS font-variant-numeric keywords.
fn numeric_features(value: &str) -> String {
    value
        .split_whitespace()
        .filter_map(|keyword| {
            Some(match keyword {
                "ordinal" => "ordn",
                "slashed-zero" => "zero",
                "lining-nums" => "lnum",
                "oldstyle-nums" => "onum",
                "proportional-nums" => "pnum",
                "tabular-nums" => "tnum",
                "diagonal-fractions" => "frac",
                "stacked-fractions" => "afrc",
                _ => return None,
            })
        })
        .map(|tag| format!("\"{tag}\" 1"))
        .collect::<Vec<_>>()
        .join(", ")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Decoration {
    LineThrough,
    Underline,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Transform {
    None,
    Uppercase,
    Lowercase,
    Capitalize,
}

/// CSS's collapsible white space; a no-break or ideographic space is text.
pub(crate) fn collapsible(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r' | '\u{c}')
}

impl Transform {
    pub(crate) fn apply(self, text: &str) -> String {
        match self {
            Self::None => text.to_owned(),
            Self::Uppercase => text.to_uppercase(),
            Self::Lowercase => text.to_lowercase(),
            Self::Capitalize => {
                let mut out = String::with_capacity(text.len());
                let mut start = true;
                for c in text.chars() {
                    let upper = start && c.is_alphanumeric();
                    start = c.is_whitespace();
                    if upper {
                        out.extend(c.to_uppercase());
                    } else {
                        out.push(c);
                    }
                }
                out
            }
        }
    }
}

/// Text painted for each record: transformed labels, editor values, placeholders or masked secrets.
pub(crate) fn display_texts(records: &[Record], styles: &[TextStyle]) -> Vec<String> {
    records
        .iter()
        .zip(styles)
        .map(|(record, style)| {
            if !matches!(record.tag, tag::INPUT | tag::TEXTAREA | tag::SEARCH) {
                return style.transform.apply(&style.collapse.apply(&record.text));
            }
            let value = record.string(field::INPUT_VALUE).unwrap_or("");
            let text = if value.is_empty() {
                record.string(field::PLACEHOLDER).unwrap_or("").to_owned()
            } else if let Some(shown) = record.string(field::DISPLAY_VALUE) {
                // A date or time field shows its ISO value in the user's format.
                shown.to_owned()
            } else if record.number(field::SECURE) == Some(1.0) {
                "\u{2022}".repeat(value.chars().count())
            } else {
                value.to_owned()
            };
            if matches!(record.tag, tag::INPUT | tag::SEARCH) {
                single_line(&text)
            } else {
                text
            }
        })
        .collect()
}

/// A single-line editor's painted text: each line break shows as one space.
pub(crate) fn single_line(text: &str) -> String {
    text.replace(['\r', '\n', '\u{2028}', '\u{2029}'], " ")
}

pub(crate) fn computed(records: &[Record], directions: &[bool]) -> Vec<TextStyle> {
    let mut styles: Vec<TextStyle> = Vec::with_capacity(records.len());
    for (index, record) in records.iter().enumerate() {
        let parent = record.parent.map(|p| &styles[p]);
        let font_size = record
            .number(field::FONT_SIZE)
            .unwrap_or_else(|| parent.as_ref().map(|p| p.size).unwrap_or(14.0));
        let max_text_scale = record
            .number(field::TEXT_SCALE_MAX)
            .or_else(|| parent.as_ref().and_then(|p| p.max_text_scale));
        // Decorations propagate through layout descendants; `none` only
        // removes a node's own decoration, not one drawn by its ancestor.
        // Links underline by default; an authored decoration line replaces that.
        let link = record.tag == tag::LINK;
        let decoration = parent.as_ref().and_then(|p| p.decoration).or_else(|| {
            match record.string(field::TEXT_DECORATION_LINE) {
                Some("line-through") => Some((index, Decoration::LineThrough)),
                Some("underline") => Some((index, Decoration::Underline)),
                None if link => Some((index, Decoration::Underline)),
                _ => None,
            }
        });
        let transform = match record.string(field::TEXT_TRANSFORM) {
            Some("uppercase") => Transform::Uppercase,
            Some("lowercase") => Transform::Lowercase,
            Some("capitalize") => Transform::Capitalize,
            Some(_) => Transform::None,
            None => parent
                .as_ref()
                .map(|p| p.transform)
                .unwrap_or(Transform::None),
        };
        let (nowrap, collapse) = match record.string(field::WHITE_SPACE) {
            Some("nowrap") => (true, Collapse::All),
            Some("pre") => (true, Collapse::None),
            Some("pre-wrap") => (false, Collapse::None),
            Some("pre-line") => (false, Collapse::Spaces),
            Some(_) => (false, Collapse::All),
            None => parent
                .as_ref()
                .map(|p| (p.nowrap, p.collapse))
                .unwrap_or((false, Collapse::All)),
        };
        let select = match record.string(field::USER_SELECT) {
            Some("text") => 1,
            Some("all") => 2,
            Some(_) => 0,
            None => parent.as_ref().map(|p| p.select).unwrap_or(0),
        };
        let features = match record.string(field::FONT_VARIANT_NUMERIC) {
            Some(value) => numeric_features(value),
            None => parent
                .as_ref()
                .map(|p| p.features.clone())
                .unwrap_or_default(),
        };
        let align = match record.string(field::TEXT_ALIGN) {
            Some("left") => Alignment::Left,
            Some("right") => Alignment::Right,
            Some("center") => Alignment::Center,
            Some("justify") => Alignment::Justify,
            Some("end") => Alignment::End,
            Some("start") => Alignment::Start,
            _ if record.tag == tag::BUTTON => Alignment::Center,
            _ => parent.as_ref().map(|p| p.align).unwrap_or(Alignment::Start),
        };
        let word_break = match record.string(field::WORD_BREAK) {
            Some("break-all") => 1,
            Some("keep-all") => 2,
            Some("normal") => 0,
            _ => parent.as_ref().map(|p| p.word_break).unwrap_or(0),
        };
        let overflow_wrap = match record.string(field::OVERFLOW_WRAP) {
            Some("break-word") => 1,
            Some("anywhere") => 2,
            Some("normal") => 0,
            _ => parent.as_ref().map(|p| p.overflow_wrap).unwrap_or(0),
        };
        let family = record
            .string(field::FONT_FAMILY)
            .map(Family::parse)
            .unwrap_or_else(|| {
                parent
                    .as_ref()
                    .map(|p| p.family.clone())
                    .unwrap_or(Family::Sans)
            });
        let italic = record
            .string(field::FONT_STYLE)
            .map(|style| style == "italic")
            .unwrap_or_else(|| parent.as_ref().is_some_and(|p| p.italic));
        let weight = record
            .number(field::FONT_WEIGHT)
            .unwrap_or_else(|| parent.as_ref().map(|p| p.weight).unwrap_or(400.0));
        let line_height = record
            .number(field::LINE_HEIGHT)
            .or_else(|| parent.as_ref().and_then(|p| p.line_height));
        let letter_spacing = record
            .number(field::LETTER_SPACING)
            .unwrap_or_else(|| parent.as_ref().map(|p| p.letter_spacing).unwrap_or(0.0));
        let color = match record.string(field::COLOR) {
            // `currentColor` on `color` itself is the inherited colour, as in CSS.
            Some("currentColor") => parent
                .as_ref()
                .map(|p| p.color.clone())
                .unwrap_or("text".into()),
            Some(color) => color.to_owned(),
            None => {
                // A button is unstyled, as HTML's: its ink pairs with a fill it sets, else inherits.
                if let Some(ink) = (record.tag == tag::BUTTON)
                    .then(|| button_ink(record))
                    .flatten()
                {
                    ink
                } else if link {
                    "accent".into()
                } else if matches!(
                    record.tag,
                    tag::CHECKBOX | tag::SWITCH | tag::RADIO | tag::RADIO_OPTION
                ) && record.number(field::ENABLED) == Some(0.0)
                {
                    // A disabled choice takes the disabled ink as a whole, label with indicator;
                    // a disabled group's options inherit it.
                    "text-faint".into()
                } else {
                    parent
                        .as_ref()
                        .map(|p| p.color.clone())
                        .unwrap_or("text".into())
                }
            }
        };
        styles.push(TextStyle {
            size: font_size,
            max_text_scale,
            family,
            italic,
            weight,
            line_height,
            letter_spacing,
            color,
            align,
            word_break,
            overflow_wrap,
            decoration,
            transform,
            nowrap,
            collapse,
            features,
            rtl: directions[index],
            run_dir: match record.string(field::DIRECTION) {
                Some("auto") => RunDirection::Auto,
                Some("ltr") => RunDirection::Ltr,
                Some("rtl") => RunDirection::Rtl,
                _ => RunDirection::Inherit,
            },
            select,
        });
    }
    styles
}

/// An unstyled button's text: the pair of its fill when the fill is a role with an `on-` pair,
/// `text` over any other fill, and `on-accent` over the default accent fill.
fn button_ink(record: &crate::protocol::Record) -> Option<String> {
    let fill = record.string(field::BACKGROUND);
    if fill.is_none() && record.string(field::BACKGROUND_GRADIENT).is_none() {
        return None;
    }
    let role = fill
        .and_then(|fill| fill.split('/').next())
        .unwrap_or_default();
    let paired = format!("on-{role}");
    Some(if lingxia_theme::Role::from_name(&paired).is_some() {
        paired
    } else {
        "text".into()
    })
}
