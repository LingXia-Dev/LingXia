//! A written theme, before completion and fitting.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

use crate::{ColorUse, Font, Oklch, PackedFont, Rgba, Role, SYSTEM_FAMILY, is_easing, is_kebab};

use super::json::{Entry, Json, Node};

/// Whose look a file is: an lxapp's `theme.json`, or an app's `themes/<id>.json`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    Lxapp,
    Host,
}

/// A line of one of the files a theme is read from; the first is its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Default, Deserialize, Serialize)]
pub struct At {
    #[serde(skip)]
    pub file: usize,
    #[serde(skip)]
    pub line: usize,
}

#[derive(Clone, Debug)]
pub struct Fault {
    pub at: At,
    pub text: String,
}

/// A color in one look.
#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
pub struct Paint {
    pub color: Rgba,
    /// Written for this very look, so used exactly; one color for both looks is moved where it
    /// would not show.
    pub named: bool,
    #[serde(skip)]
    pub at: At,
}

/// A color in light and in dark.
pub type Looks = [Option<Paint>; 2];
pub const LOOKS: [&str; 2] = ["light", "dark"];

/// A list of colors in one look.
pub type Series = Vec<Option<Paint>>;

/// A color the author named, with what it is for.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Own {
    pub looks: Looks,
    pub usage: ColorUse,
    pub on: Vec<String>,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
pub struct TextSize {
    pub size: f32,
    /// Without one the step keeps its proportion.
    pub leading: Option<f32>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub enum Radius {
    /// The corner of buttons and fields; the other steps follow.
    All(f32),
    Steps(Vec<(String, f32)>),
}

/// A font file of a theme.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(from = "String", into = "String")]
pub enum Source {
    /// As a file writes it, from `./` or `../`. A [`Pack`](crate::Pack) takes none of these.
    Path(String),
    /// As a build ships it.
    Packed(PackedFont),
}

impl From<String> for Source {
    fn from(text: String) -> Self {
        PackedFont::parse(&text).map_or(Self::Path(text), Self::Packed)
    }
}

impl From<Source> for String {
    fn from(source: Source) -> Self {
        match source {
            Source::Path(path) => path,
            Source::Packed(font) => font.into(),
        }
    }
}

/// What `sans`, `serif` or `mono` was written as.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(from = "Font<Source>", into = "Font<Source>")]
pub struct Face {
    pub font: Font<Source>,
    /// The line of each file, or of `"system"`.
    pub at: Vec<At>,
}

impl From<Font<Source>> for Face {
    fn from(font: Font<Source>) -> Self {
        let at = vec![At::default(); font.files().len().max(1)];
        Self { font, at }
    }
}

impl From<Face> for Font<Source> {
    fn from(face: Face) -> Self {
        face.font
    }
}

/// One file as written, or several put together by [`Theme::take`].
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct Theme {
    /// LingXia's colors, `accent` included.
    pub colors: BTreeMap<String, Looks>,
    /// Only needed while merging this file. The shipped theme already has the resets applied.
    #[serde(skip)]
    reset_colors: bool,
    /// The looks a file under this one wrote and this one's new color makes again: they are
    /// computed, not filled in from the other look.
    pub again: BTreeSet<(String, usize)>,
    /// Explicit resets survive the merge, even when neither look has paint.
    pub automatic: BTreeSet<(String, usize)>,
    /// `chart` and `hue`.
    pub lists: BTreeMap<String, [Option<Series>; 2]>,
    pub own: BTreeMap<String, Own>,
    /// The text on each own fill, by the fill's name, with the line of its key.
    pub labels: BTreeMap<String, (At, Looks)>,
    pub font: [Option<Face>; 3],
    pub text: Vec<(String, TextSize)>,
    /// Each file's, the first written over by the next.
    pub radius: Vec<Radius>,
    pub glass: Option<crate::GlassMode>,
    pub spacing: Option<f32>,
    pub duration: [Option<u32>; 3],
    pub ease: [Option<String>; 3],
    /// Colors that were written but could not be read: nothing is said about how they show.
    pub broken: BTreeSet<String>,
    #[serde(skip)]
    pub(super) unreadable: bool,
}

pub const KEYS: [&str; 10] = [
    "accent",
    "colors",
    "font",
    "text-size",
    "radius",
    "glass",
    "spacing",
    "duration",
    "ease",
    "extends",
];
pub const SLOTS: [&str; 3] = ["sans", "serif", "mono"];
pub const TEXT_STEPS: [&str; 8] = ["xs", "sm", "base", "lg", "xl", "2xl", "3xl", "4xl"];
pub const RADIUS_STEPS: [&str; 6] = ["sm", "md", "lg", "xl", "2xl", "3xl"];
pub const DURATIONS: [&str; 3] = ["fast", "base", "slow"];
pub const EASES: [&str; 3] = ["standard", "enter", "exit"];
/// Past this a card or a dialog turns into a circle.
pub const LARGEST_RADIUS: f64 = 24.0;
const LISTS: [&str; 2] = ["chart", "hue"];
pub(super) const GROUNDS: [&str; 6] = [
    "canvas",
    "surface",
    "surface-raised",
    "surface-sunken",
    "surface-overlay",
    "shell",
];

pub const PLACES: [&str; 8] = [
    "first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth",
];

/// How a color of LingXia's is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A ground or a line: what is right in light is wrong in dark, so its look is named.
    Ground,
    /// Text: its look is named, a dark color being the one for light.
    Ink,
    /// One color is enough.
    One,
    /// One color is used in both looks as it is.
    Plain,
}

/// LingXia's colors a file may write under `colors`, in the order an editor offers them: the first
/// thirteen are chosen, the others computed. Only a host's file has `shell`.
pub const COLORS: [(&str, Kind); 26] = [
    ("canvas", Kind::Ground),
    ("surface", Kind::Ground),
    ("surface-raised", Kind::Ground),
    ("surface-sunken", Kind::Ground),
    ("line", Kind::Ground),
    ("line-strong", Kind::Ground),
    ("text", Kind::Ink),
    ("text-muted", Kind::Ink),
    ("text-faint", Kind::Ink),
    ("danger", Kind::One),
    ("success", Kind::One),
    ("warning", Kind::One),
    ("info", Kind::One),
    ("shell", Kind::Ground),
    ("accent-solid", Kind::One),
    ("accent-soft", Kind::Ground),
    ("on-accent-soft", Kind::Ink),
    ("focus", Kind::One),
    ("surface-overlay", Kind::Ground),
    ("danger-solid", Kind::One),
    ("danger-soft", Kind::Ground),
    ("success-soft", Kind::Ground),
    ("warning-soft", Kind::Ground),
    ("info-soft", Kind::Ground),
    ("shadow", Kind::Plain),
    ("scrim", Kind::Plain),
];
const CHOSEN: usize = 13;

/// What is made from each color, and so is not kept from a file under one that writes it new.
const FAMILIES: [(&str, &[&str]); 7] = [
    (
        "accent",
        &["accent-solid", "accent-soft", "on-accent-soft", "focus"],
    ),
    ("danger", &["danger-solid", "danger-soft"]),
    ("success", &["success-soft"]),
    ("warning", &["warning-soft"]),
    ("info", &["info-soft"]),
    ("canvas", &["shell", "scrim"]),
    ("surface-raised", &["surface-overlay"]),
];

/// A name that begins with one of these is LingXia's, so that a family can grow.
const WORDS: [&str; 13] = [
    "accent", "surface", "line", "text", "danger", "success", "warning", "info", "chart", "hue",
    "shell", "media", "on",
];

/// What people call these colors elsewhere, and here.
const ELSEWHERE: [(&str, &str); 8] = [
    ("background", "canvas"),
    ("foreground", "text"),
    ("card", "surface"),
    ("popover", "surface-overlay"),
    ("border", "line"),
    ("ring", "focus"),
    ("destructive", "danger"),
    ("primary", "accent"),
];

pub fn kind_of(name: &str) -> Option<Kind> {
    COLORS
        .iter()
        .find(|(known, _)| *known == name)
        .map(|(_, kind)| *kind)
}

/// Whether a color may let its ground through. A ground may not, nor what carries text.
fn translucent(name: &str) -> bool {
    matches!(kind_of(name), Some(Kind::Ink | Kind::Plain)) || matches!(name, "line" | "line-strong")
}

/// Why a color of LingXia's is not written, when it is one it makes itself.
pub(super) fn made(name: &str) -> Option<String> {
    let role = Role::from_name(name)?;
    if kind_of(name).is_some() || role == Role::Accent {
        return None;
    }
    if role == Role::OnMedia {
        return Some("on-media is not written: it is white".to_owned());
    }
    if let Some(ground) = name.strip_prefix("on-") {
        return Some(format!(
            "{name} is not written: it is white or near-black, whichever reads on {ground}"
        ));
    }
    for list in LISTS {
        let Some(rest) = name
            .strip_prefix(list)
            .and_then(|rest| rest.strip_prefix('-'))
        else {
            continue;
        };
        if let Ok(place @ 1..=8) = rest.parse::<usize>() {
            let place = PLACES[place - 1];
            return Some(format!(
                r##"{name} is the {place} of the list {list}: "{list}": ["#2563eb", "#c2410c"]"##
            ));
        }
        return Some(format!("{name} is not written: it follows {list}"));
    }
    let from = match name {
        "knob" => "accent-solid",
        "selection" => "accent-soft",
        "media" | "media-canvas" | "neutral-soft" => "canvas",
        _ => ["-mark", "-hover", "-pressed", "-on-raised", "-on-overlay"]
            .into_iter()
            .find_map(|end| name.strip_suffix(end))?,
    };
    Some(format!("{name} is not written: it follows {from}"))
}

/// The Tailwind class `name` would take over as a color, if there is one.
fn tailwind_class(name: &str) -> Option<String> {
    #[derive(serde::Deserialize)]
    struct Names {
        names: BTreeMap<String, String>,
        /// What stands before a shade, `-50` to `-950`, with the prefix of its class.
        shades: BTreeMap<String, String>,
    }
    static NAMES: std::sync::LazyLock<Names> = std::sync::LazyLock::new(|| {
        serde_json::from_str(include_str!("tailwind-names.json")).expect("names map to classes")
    });
    if let Some(class) = NAMES.names.get(name) {
        return Some(class.clone());
    }
    let (family, shade) = name.rsplit_once('-')?;
    let shade: u32 = shade.parse().ok()?;
    if !(matches!(shade, 50 | 950) || shade.is_multiple_of(100) && (100..=900).contains(&shade)) {
        return None;
    }
    let prefix = NAMES.shades.get(family)?;
    Some(format!("{prefix}-{name}"))
}

/// The one of `names` that `word` is but for a slip of the keyboard: a letter left out or struck
/// twice, two of them swapped, or one wrong in a word of six or more. Anything further is a word
/// of its own, and a guess would send its author the wrong way.
pub fn meant<'a>(word: &str, names: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    let word: Vec<char> = word.chars().collect();
    names.into_iter().find(|name| {
        let name: Vec<char> = name.chars().collect();
        let same = word.iter().zip(&name).take_while(|(a, b)| a == b).count();
        let (typed, right) = (&word[same..], &name[same..]);
        match (typed, right) {
            ([], []) => false,
            (typed, [_, rest @ ..]) if typed == rest => true,
            ([extra, typed @ ..], right) if typed == right => {
                same > 0 && word[same - 1] == *extra || typed.first() == Some(extra)
            }
            ([a, b, typed @ ..], [c, d, right @ ..]) if typed == right && a == d && b == c => true,
            ([_, typed @ ..], [_, right @ ..]) => typed == right && name.len() >= 6,
            _ => false,
        }
    })
}

/// `a, b and c`.
pub fn listed<S: AsRef<str>>(names: &[S], last: &str) -> String {
    match names {
        [] => String::new(),
        [one] => one.as_ref().to_owned(),
        [names @ .., end] => {
            let names: Vec<&str> = names.iter().map(AsRef::as_ref).collect();
            format!("{} {last} {}", names.join(", "), end.as_ref())
        }
    }
}

/// `color` as the line to write for a color that names its look, and the look it leaves alone.
fn named_look(color: Rgba, kind: Kind) -> (String, &'static str) {
    let pale = color.oklch().l >= 0.6;
    let (look, other) = if pale == (kind == Kind::Ink) {
        ("dark", "light")
    } else {
        ("light", "dark")
    };
    (format!(r#"{{ "{look}": "{}" }}"#, color.hex()), other)
}

pub(super) fn parse_color(text: &str) -> Result<Rgba, String> {
    if text.trim().eq_ignore_ascii_case("auto") {
        return Err(r#"write "auto" to compute the color from the others"#.to_owned());
    }
    serde_json::from_value(text.into()).map_err(|error: serde_json::Error| {
        let why = error.to_string();
        // Most of what is wrong with a color says what to write; a word that is none does not.
        if why.ends_with("is not a color") {
            format!(r##"{why} such as "#2563eb""##)
        } else {
            why
        }
    })
}

/// How a color of `kind` is written, for an author to copy.
fn forms(kind: Kind, name: &str) -> &'static str {
    match kind {
        Kind::One => r##""#2563eb", or { "light": "#1d4ed8", "dark": "#8ab4ff" }"##,
        Kind::Ink => r##"{ "light": "#18181b", "dark": "#f4f4f5" }"##,
        Kind::Plain if name.starts_with("on-") => r##""#ffffff""##,
        Kind::Plain => r##""#000000""##,
        Kind::Ground if name.starts_with("line") => {
            r##"{ "light": "#d4d4d8", "dark": "#3f3f46" }"##
        }
        Kind::Ground => r##"{ "light": "#f4f4f5", "dark": "#18181b" }"##,
    }
}

const LIST_LOOKS: &str = r##"{ "light": ["#1d4ed8", "#b45309"], "dark": ["#8ab4ff", "#fbbf24"] }"##;

const A_LOOK: &str = r#"a look is "light" or "dark""#;

/// `name` as lowercase words with dashes, unless letters would be lost.
pub fn kebab(name: &str) -> Option<String> {
    let mut fixed = String::new();
    for c in name.chars() {
        if !c.is_ascii() {
            return None;
        }
        if c.is_ascii_uppercase() && !fixed.is_empty() && !fixed.ends_with('-') {
            fixed.push('-');
        }
        fixed.push(if c.is_ascii_alphanumeric() {
            c.to_ascii_lowercase()
        } else {
            '-'
        });
    }
    is_kebab(&fixed).then_some(fixed)
}

/// Why a color of one's own cannot have this name, with one that it can.
fn refused_name(name: &str) -> Option<String> {
    if !is_kebab(name) {
        let instead = kebab(name).map_or(", such as brand-band".to_owned(), |name| {
            format!(": write {name}")
        });
        return Some(format!(
            "{name}: the name of a color is lowercase words with dashes{instead}"
        ));
    }
    begins_with_a_word(name).or_else(|| {
        let class = tailwind_class(name)?;
        Some(format!(
            "{name} would make the class {class}, which Tailwind has already; give it another name"
        ))
    })
}

/// The first color anywhere in a value, to put into the line an author can copy.
fn some_color(node: &Node) -> Option<Rgba> {
    match &node.value {
        Json::Text(text) => parse_color(text).ok(),
        Json::List(items) => items.iter().find_map(some_color),
        Json::Object(entries) => entries.iter().find_map(|entry| some_color(&entry.node)),
        _ => None,
    }
}

fn is_look(key: &str) -> bool {
    LOOKS.contains(&key)
}

fn is_strong(key: &str) -> bool {
    key.starts_with("high-contrast")
}

fn has_key(node: &Node, key: &str) -> bool {
    matches!(&node.value, Json::Object(entries) if entries.iter().any(|entry| entry.key == key))
}

/// The number a length or a time was meant to be: `"12px"`, `"1rem"`, `"150ms"`, `"0.15s"`.
fn meant_number(text: &str) -> Option<f64> {
    let text = text.trim();
    let end = text
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(text.len());
    let number: f64 = text[..end].parse().ok()?;
    match text[end..].trim() {
        "" | "px" | "ms" => Some(number),
        "rem" | "em" => Some(number * 16.0),
        "s" => Some((number * 1000.0).round()),
        _ => None,
    }
}

/// Reads one file, noting what is wrong with it.
struct Reader<'a> {
    owner: Owner,
    file: usize,
    faults: &'a mut Vec<Fault>,
    theme: Theme,
}

fn automatic(node: &Node) -> bool {
    matches!(&node.value, Json::Text(word) if word == "auto")
}

impl Reader<'_> {
    fn at(&self, line: usize) -> At {
        At {
            file: self.file,
            line,
        }
    }

    fn fault(&mut self, line: usize, text: impl Into<String>) {
        let at = self.at(line);
        self.faults.push(Fault {
            at,
            text: text.into(),
        });
    }

    /// The entries of an object, each key once; `what` is what a value of another kind is told.
    fn entries<'n>(&mut self, node: &'n Node, what: &str) -> Vec<&'n Entry> {
        let Json::Object(all) = &node.value else {
            self.fault(node.line, format!("{what}, not {}", node.shown()));
            return Vec::new();
        };
        let mut entries: Vec<&Entry> = Vec::new();
        for entry in all {
            match entries.iter_mut().find(|other| other.key == entry.key) {
                Some(other) => {
                    let first = std::mem::replace(other, entry).line;
                    self.fault(
                        entry.line,
                        format!(
                            "{} is written twice (lines {first} and {})",
                            entry.key, entry.line
                        ),
                    );
                }
                None => entries.push(entry),
            }
        }
        entries
    }

    /// The color `node` writes for `what`, such as `canvas in dark`.
    fn color(&mut self, node: &Node, what: &str, translucent: bool) -> Option<Rgba> {
        let Json::Text(text) = &node.value else {
            self.theme.unreadable = true;
            self.fault(
                node.line,
                format!(
                    r##"{what} is a color such as "#2563eb", not {}"##,
                    node.shown()
                ),
            );
            return None;
        };
        match parse_color(text) {
            Ok(color) if color.0[3] < 255 && !translucent => {
                let Rgba([r, g, b, _]) = color;
                let opaque = Rgba([r, g, b, 255]).hex();
                self.fault(
                    node.line,
                    format!("{what}: {text} lets what is behind it through; write one that does not, such as {opaque}"),
                );
                None
            }
            Ok(color) => Some(color),
            Err(why) => {
                self.theme.unreadable = true;
                self.fault(node.line, format!("{what}: {why}"));
                None
            }
        }
    }

    /// One color of LingXia's: a color, or one for each look.
    fn looks(&mut self, entry: &Entry, kind: Kind, translucent: bool) -> Looks {
        let name = &entry.key;
        let mut looks: Looks = [None, None];
        if automatic(&entry.node) {
            for look in 0..2 {
                self.theme.automatic.insert((name.clone(), look));
            }
            return looks;
        }
        let forms = forms(kind, name);
        match &entry.node.value {
            Json::Object(_) => {
                let entries = self.entries(&entry.node, "");
                if entries.is_empty() {
                    self.fault(
                        entry.line,
                        format!("{name} has no color; write \"{name}\": {forms}"),
                    );
                }
                let (known, strange): (Vec<&Entry>, Vec<&Entry>) = entries
                    .into_iter()
                    .partition(|each| is_look(&each.key) || is_strong(&each.key));
                for each in &known {
                    self.look(name, each, translucent, &mut looks);
                }
                if let Some(first) = strange.first() {
                    let keys: Vec<&str> = strange.iter().map(|each| each.key.as_str()).collect();
                    let one = some_color(&entry.node)
                        .filter(|_| known.is_empty() && kind == Kind::One)
                        .map_or(String::new(), |color| {
                            format!(r#"; one color is enough: "{name}": "{}""#, color.hex())
                        });
                    self.fault(
                        first.line,
                        format!("{name} has no key {}; {A_LOOK}{one}", listed(&keys, "or")),
                    );
                    self.theme.broken.insert(name.clone());
                }
            }
            Json::Text(_) => {
                if let Some(color) = self.color(&entry.node, name, translucent) {
                    if matches!(kind, Kind::Ground | Kind::Ink) {
                        let (line, other) = named_look(color, kind);
                        self.fault(
                            entry.node.line,
                            format!(
                                "{name} names its look: write {line}, and {other} stays as it is"
                            ),
                        );
                        self.theme.broken.insert(name.clone());
                    } else {
                        let paint = Paint {
                            color,
                            named: false,
                            at: self.at(entry.node.line),
                        };
                        looks = [Some(paint); 2];
                    }
                } else {
                    self.theme.broken.insert(name.clone());
                }
            }
            _ => {
                self.theme.unreadable = true;
                self.fault(
                    entry.node.line,
                    format!(
                        "{name} is one color, not {}; write \"{name}\": {forms}",
                        entry.node.shown()
                    ),
                );
                self.theme.broken.insert(name.clone());
            }
        }
        looks
    }

    /// `light` or `dark` of the color `name`; a look of high contrast is refused.
    fn look(&mut self, name: &str, each: &Entry, translucent: bool, looks: &mut Looks) {
        let key = each.key.as_str();
        let Some(slot) = LOOKS.iter().position(|look| *look == key) else {
            self.fault(
                each.line,
                format!("{name} takes light and dark; high contrast is made from them"),
            );
            self.theme.broken.insert(name.to_owned());
            return;
        };
        if automatic(&each.node) {
            self.theme.automatic.insert((name.to_owned(), slot));
            return;
        }
        match self.color(&each.node, &format!("{name} in {key}"), translucent) {
            Some(color) => {
                looks[slot] = Some(Paint {
                    color,
                    named: true,
                    at: self.at(each.node.line),
                });
            }
            None => {
                self.theme.broken.insert(name.to_owned());
            }
        }
    }

    fn file(&mut self, root: &Node) -> Option<(String, usize)> {
        let mut extends = None;
        for entry in self.entries(
            root,
            r##"a theme is an object such as { "accent": "#2563eb" }"##,
        ) {
            let node = &entry.node;
            match entry.key.as_str() {
                "$schema" => {}
                "accent" => {
                    let looks = self.looks(entry, Kind::One, false);
                    self.theme.colors.insert("accent".to_owned(), looks);
                }
                "colors" => {
                    let what =
                        r##"colors is an object such as { "canvas": { "dark": "#000000" } }"##;
                    for entry in self.entries(node, what) {
                        self.under_colors(entry);
                    }
                }
                "font" => self.font(node),
                "text-size" => self.text_size(node),
                "radius" => self.radius(node),
                "glass" => {
                    use crate::GlassMode;
                    self.theme.glass = match &node.value {
                        Json::Text(mode) if mode == "auto" => Some(GlassMode::Auto),
                        Json::Text(mode) if mode == "solid" => Some(GlassMode::Solid),
                        _ => {
                            self.fault(node.line, r#"glass is "auto" or "solid""#);
                            None
                        }
                    };
                }
                "spacing" => {
                    let number = self.number(node, "spacing", "a number of pixels", 4.0, 64.0);
                    if number.is_some_and(|value| value as f32 == 0.0) {
                        self.fault(node.line, "spacing is more than 0; 4 is the default");
                    } else {
                        self.theme.spacing = number.map(|number| number as f32);
                    }
                }
                "duration" => {
                    let what = r#"duration takes fast, base and slow, such as { "fast": 150 }"#;
                    for (entry, step) in self.steps(node, "duration", what, &DURATIONS) {
                        let what = "a number of milliseconds";
                        let Some(number) =
                            self.number(&entry.node, &entry.key, what, 150.0, 10_000.0)
                        else {
                            continue;
                        };
                        self.theme.duration[step] = Some(number.round() as u32);
                    }
                }
                "ease" => self.ease(node),
                "extends" => extends = self.extends(node),
                key => {
                    let why = self.unknown_key(key, node);
                    self.fault(entry.line, why);
                }
            }
        }
        extends
    }

    fn unknown_key(&self, key: &str, node: &Node) -> String {
        if key == "*" {
            return r#"write "colors": { "*": "auto" } to reset LingXia's colors"#.into();
        }
        if key == "text" {
            let color = some_color(node).unwrap_or(Rgba([0x22, 0x22, 0x22, 255]));
            return format!(
                r#"text is a color: "colors": {{ "text": {} }}. The sizes of text are "text-size""#,
                named_look(color, Kind::Ink).0
            );
        }
        if is_look(key) {
            return look_inside(key, node);
        }
        if kind_of(key).is_some() || LISTS.contains(&key) || has_key(node, "use") {
            return format!(r#"{key} goes in colors: "colors": {{ "{key}": … }}"#);
        }
        match meant(key, KEYS) {
            Some(name) => format!("a theme has no key {key}; did you mean {name}?"),
            None => format!(
                "a theme has no key {key}; it takes {}",
                listed(&KEYS, "and")
            ),
        }
    }

    fn under_colors(&mut self, entry: &Entry) {
        let (name, node) = (entry.key.as_str(), &entry.node);
        if name == "*" {
            if automatic(node) {
                self.theme.reset_colors = true;
            } else {
                self.fault(
                    entry.line,
                    r#"under colors, "*" takes only "auto" and applies to both looks"#,
                );
            }
            return;
        }
        let own = has_key(node, "use");
        if LISTS.contains(&name) && !own {
            return self.list(entry);
        }
        if let Some(kind) = kind_of(name)
            && !own
        {
            if name == "shell" && self.owner == Owner::Lxapp {
                if self.file == 0 {
                    self.fault(
                        entry.line,
                        "only the theme of an app has shell, the ground around its pages; an lxapp sets canvas, the floor of its pages",
                    );
                }
                return;
            }
            let looks = self.looks(entry, kind, translucent(name));
            self.theme.colors.insert(name.to_owned(), looks);
            return;
        }
        let why = if name == "accent" {
            let color = some_color(node).map_or("#2563eb".to_owned(), Rgba::hex);
            format!(r#"accent stands beside colors, at the top of the file: "accent": "{color}""#)
        } else if is_look(name) {
            look_inside(name, node)
        } else if is_strong(name) {
            "a color takes light and dark; high contrast is made from them".to_owned()
        } else if own && (Role::from_name(name).is_some() || LISTS.contains(&name)) {
            format!(
                r#"{name} is a color of LingXia's and takes no "use". If it is a color of your own, give it another name, here and in its classes (bg-{name}, …)"#
            )
        } else if let Some(why) = made(name) {
            why
        } else if let Some(fill) = name.strip_prefix("on-").filter(|_| !own) {
            let looks = self.looks(entry, Kind::Plain, false);
            let at = self.at(entry.line);
            self.theme.labels.insert(fill.to_owned(), (at, looks));
            return;
        } else if own {
            return self.own(entry);
        } else if automatic(node) {
            self.theme.unreadable = true;
            format!(
                r#"{name} is a color of your own. Give it a color and a use, or leave it out to keep the product's color"#
            )
        } else {
            self.unknown_color(name, node)
        };
        self.theme.broken.insert(name.to_owned());
        self.fault(entry.line, why);
    }

    fn unknown_color(&self, name: &str, node: &Node) -> String {
        if KEYS.contains(&name) {
            return format!("{name} stands beside colors, at the top of the file");
        }
        if let Some((_, here)) = ELSEWHERE.iter().find(|(there, _)| *there == name) {
            let place = if *here == "accent" {
                ", at the top of the file"
            } else {
                ""
            };
            return format!("{name} is not a color of LingXia's; its name here is {here}{place}");
        }
        let host = self.owner == Owner::Host;
        let known = COLORS
            .iter()
            .map(|(name, _)| *name)
            .filter(|name| host || *name != "shell")
            .chain(LISTS);
        let meant = meant(name, known);
        if meant.is_none()
            && let Some(why) = begins_with_a_word(name)
        {
            return why;
        }
        let what = match meant {
            Some(meant) => format!("; did you mean {meant}?"),
            None => {
                let names: Vec<&str> = COLORS[..CHOSEN].iter().map(|(name, _)| *name).collect();
                format!(
                    r#". The main color is "accent", at the top of the file; the colors to choose are {}."#,
                    listed(&names, "and")
                )
            }
        };
        // An example that can be copied as it stands, under the author's name where it may be one.
        let own = kebab(name)
            .filter(|name| refused_name(name).is_none() && Role::from_name(name).is_none())
            .unwrap_or("brand-band".to_owned());
        let mut looks: Vec<String> = match &node.value {
            Json::Object(entries) => entries
                .iter()
                .filter(|entry| is_look(&entry.key))
                .filter_map(|entry| Some((&entry.key, some_color(&entry.node)?)))
                .map(|(look, color)| format!(r#""{look}": "{}""#, color.hex()))
                .collect(),
            _ => Vec::new(),
        };
        if looks.is_empty() {
            let color = some_color(node).map_or("#2563eb".to_owned(), Rgba::hex);
            looks.push(format!(r#""light": "{color}""#));
        }
        format!(
            r#"{name} is not a color of LingXia's{what} For a color of your own: "{own}": {{ {}, "use": "fill" }}"#,
            looks.join(", ")
        )
    }

    /// A color of the author's own.
    fn own(&mut self, entry: &Entry) {
        let name = entry.key.as_str();
        let before = self.faults.len();
        if let Some(why) = refused_name(name) {
            self.fault(entry.line, why);
        }
        let mut looks: Looks = [None, None];
        let (mut usage, mut on) = (None, vec!["canvas".to_owned(), "surface".to_owned()]);
        let entries = self.entries(&entry.node, "");
        let fill = entries.iter().any(|each| {
            each.key == "use" && matches!(&each.node.value, Json::Text(text) if text == "fill")
        });
        for each in entries {
            let node = &each.node;
            match each.key.as_str() {
                "use" => {
                    usage = match &node.value {
                        Json::Text(text) if text == "text" => Some(ColorUse::Text),
                        Json::Text(text) if text == "graphic" => Some(ColorUse::Graphic),
                        Json::Text(text) if text == "fill" => Some(ColorUse::Fill),
                        _ => {
                            self.fault(
                                node.line,
                                format!(
                                    r#"{name}: "use" is "text", "graphic" or "fill", not {}"#,
                                    node.shown()
                                ),
                            );
                            None
                        }
                    }
                }
                "on" => {
                    if let Some(grounds) = self.grounds(name, node) {
                        on = grounds;
                    }
                }
                key if is_look(key) || is_strong(key) => {
                    if automatic(node) {
                        self.theme.unreadable = true;
                        self.fault(
                            node.line,
                            format!("{name} in {} needs a color of your own", each.key),
                        );
                    } else {
                        self.look(name, each, !fill, &mut looks);
                    }
                }
                key => {
                    // A color under it is one for a look.
                    let takes = match some_color(node) {
                        Some(_) => A_LOOK,
                        None => "it takes light, dark, use and on",
                    };
                    self.fault(each.line, format!("{name} has no key {key}; {takes}"));
                }
            }
        }
        if looks.iter().all(Option::is_none) && self.faults.len() == before {
            self.fault(
                entry.line,
                format!(r##"{name} has no color; write its look, such as "light": "#2563eb""##),
            );
        }
        // Lightness alone cannot make it show: how it does depends on what is under it.
        if let [Some(paint), None] | [None, Some(paint)] = looks
            && paint.color.0[3] < 255
            && self.faults.len() == before
        {
            let missing = usize::from(looks[1].is_none());
            let tone = paint.color.oklch();
            let l = [tone.l.min(0.45), tone.l.max(0.8)][missing];
            let mut pair = [paint.color; 2];
            pair[missing] = Oklch { l, ..tone }.rgba(paint.color.0[3]);
            self.fault(
                paint.at.line,
                format!(
                    r#"{name} lets its ground through, so it names both looks: "light": "{}", "dark": "{}""#,
                    pair[0].hex(),
                    pair[1].hex()
                ),
            );
        }
        // A page shown as a sheet has the overlay in the place of both.
        let overlay = Role::SurfaceOverlay.name();
        if on
            .iter()
            .any(|ground| matches!(ground.as_str(), "canvas" | "surface"))
            && !on.iter().any(|ground| ground == overlay)
        {
            on.push(overlay.to_owned());
        }
        match usage {
            Some(usage) if self.faults.len() == before => {
                self.theme
                    .own
                    .insert(name.to_owned(), Own { looks, usage, on });
            }
            _ => {
                self.theme.broken.insert(name.to_owned());
            }
        }
    }

    fn grounds(&mut self, name: &str, node: &Node) -> Option<Vec<String>> {
        let Json::List(items) = &node.value else {
            self.fault(
                node.line,
                format!(
                    r#"{name}: "on" is a list of what it is drawn on, such as ["surface"], not {}"#,
                    node.shown()
                ),
            );
            return None;
        };
        let known = || {
            Role::ALL
                .into_iter()
                .filter(|role| role.is_ground() && !role.host_only())
        };
        let mut grounds = Vec::new();
        for item in items {
            let ground = match &item.value {
                Json::Text(text) => known().find(|role| role.name() == text),
                _ => None,
            };
            let Some(ground) = ground else {
                let written = match &item.value {
                    Json::Text(text) => text.clone(),
                    _ => item.shown(),
                };
                let meant = meant(&written, known().map(Role::name)).map_or(
                    "canvas, a surface or a soft color such as accent-soft".to_owned(),
                    str::to_owned,
                );
                self.fault(
                    item.line,
                    format!("{name} is on {written}, which is no ground; write {meant}"),
                );
                return None;
            };
            if !grounds.iter().any(|other| other == ground.name()) {
                grounds.push(ground.name().to_owned());
            }
        }
        if grounds.is_empty() {
            self.fault(
                node.line,
                format!(r#"{name}: "on" is empty; leave it out for canvas and surface"#),
            );
            return None;
        }
        Some(grounds)
    }

    /// `chart` or `hue`: a list for both looks, or one for each.
    fn list(&mut self, entry: &Entry) {
        let name = &entry.key;
        let forms = format!(
            r##""{name}": ["#2563eb", "#c2410c"], "{name}": {LIST_LOOKS}, or "{name}": "auto""##
        );
        let mut looks = [None, None];
        match &entry.node.value {
            _ if automatic(&entry.node) => looks = [Some(vec![]), Some(vec![])],
            Json::List(_) => {
                let series = self.series(name, &entry.node, name, false);
                looks = [series.clone(), series];
            }
            Json::Object(_) => {
                let entries = self.entries(&entry.node, "");
                if entries.is_empty() {
                    self.fault(entry.line, format!("{name} has no colors; write {forms}"));
                }
                for each in entries {
                    match LOOKS.iter().position(|look| *look == each.key) {
                        Some(slot) => {
                            let what = format!("{name} in {}", each.key);
                            looks[slot] = self.series(name, &each.node, &what, true);
                        }
                        None => {
                            let why = if is_strong(&each.key) {
                                format!(
                                    "{name} takes light and dark; high contrast is made from them"
                                )
                            } else {
                                format!("{name} has no key {}; {A_LOOK}", each.key)
                            };
                            self.fault(each.line, why);
                            self.theme.broken.insert(name.clone());
                        }
                    }
                }
            }
            _ => {
                self.fault(
                    entry.node.line,
                    format!("{name} is a list of colors in order: write {forms}"),
                );
                self.theme.unreadable = true;
                self.theme.broken.insert(name.clone());
            }
        }
        self.theme.lists.insert(name.clone(), looks);
    }

    fn series(&mut self, name: &str, node: &Node, what: &str, named: bool) -> Option<Series> {
        if automatic(node) {
            return Some(vec![]);
        }
        let Json::List(items) = &node.value else {
            self.theme.unreadable = true;
            self.fault(
                node.line,
                format!(
                    r##"{what} is a list of colors in order, such as ["#2563eb", "#c2410c"], not {}"##,
                    node.shown()
                ),
            );
            self.theme.broken.insert(name.to_owned());
            return None;
        };
        if items.is_empty() || items.len() > 8 {
            self.fault(
                node.line,
                format!("{what} has {} colors; it takes 1 to 8", items.len()),
            );
            self.theme.broken.insert(name.to_owned());
            return None;
        }
        if let Some(item) = items
            .iter()
            .find(|item| matches!(item.value, Json::Object(_)))
        {
            self.fault(
                item.line,
                format!(r#"{name}: each look has a list of its own: "{name}": {LIST_LOOKS}"#),
            );
            self.theme.unreadable = true;
            self.theme.broken.insert(name.to_owned());
            return None;
        }
        let colors: Series = items
            .iter()
            .zip(PLACES)
            .filter_map(|(item, place)| {
                if automatic(item) {
                    return Some(None);
                }
                let color = self.color(item, &format!("the {place} color of {what}"), false)?;
                Some(Some(Paint {
                    color,
                    named,
                    at: self.at(item.line),
                }))
            })
            .collect();
        if colors.len() < items.len() {
            self.theme.broken.insert(name.to_owned());
            return None;
        }
        Some(colors)
    }

    /// A number of 0 to `most`; `example` is one that is right.
    fn number(
        &mut self,
        node: &Node,
        what: &str,
        unit: &str,
        example: f64,
        most: f64,
    ) -> Option<f64> {
        let why = match &node.value {
            Json::Number(number) if (0.0..=most).contains(number) => return Some(*number),
            Json::Number(_) => format!("{what} goes from 0 to {most}"),
            Json::Text(text) => match meant_number(text) {
                Some(number) if number <= most => {
                    format!("{what} is {unit}; write {number}, not \"{text}\"")
                }
                _ => format!("{what} is {unit}, such as {example}, not \"{text}\""),
            },
            _ => format!("{what} is {unit}, such as {example}, not {}", node.shown()),
        };
        self.fault(node.line, why);
        None
    }

    /// The entries of `node` whose keys are among `steps`, with the place of each there.
    fn steps<'n>(
        &mut self,
        node: &'n Node,
        what: &str,
        forms: &str,
        steps: &[&'static str],
    ) -> Vec<(&'n Entry, usize)> {
        let mut found = Vec::new();
        for entry in self.entries(node, forms) {
            match steps.iter().position(|step| *step == entry.key) {
                Some(at) => found.push((entry, at)),
                None => self.fault(
                    entry.line,
                    format!(
                        "{what} has no {}; it has {}",
                        entry.key,
                        listed(steps, "and")
                    ),
                ),
            }
        }
        found
    }

    fn font(&mut self, node: &Node) {
        let forms = r#"font takes sans, serif and mono, such as { "sans": "./fonts/brand.ttf" }"#;
        for (entry, slot) in self.steps(node, "font", forms, &SLOTS) {
            let name = format!("font.{}", entry.key);
            let items = match &entry.node.value {
                Json::Text(text) if text == SYSTEM_FAMILY => {
                    self.theme.font[slot] = Some(Face {
                        font: Font::System,
                        at: vec![self.at(entry.node.line)],
                    });
                    continue;
                }
                Json::Text(_) => std::slice::from_ref(&entry.node),
                Json::List(items) if !items.is_empty() => items.as_slice(),
                _ => {
                    let why = format!(
                        "{name}: write a font file such as \"./fonts/brand.ttf\", a list of them, or \"{SYSTEM_FAMILY}\", not {}",
                        entry.node.shown()
                    );
                    self.fault(entry.node.line, why);
                    continue;
                }
            };
            let (mut files, mut at) = (Vec::new(), Vec::new());
            for item in items {
                match font_file(item) {
                    Ok(file) => {
                        files.push(Source::Path(file.to_owned()));
                        at.push(self.at(item.line));
                    }
                    Err(why) => self.fault(item.line, format!("{name}: {why}")),
                }
            }
            // One file that cannot be used costs the whole key: the rest alone is another font.
            if files.len() == items.len() {
                self.theme.font[slot] = Some(Face {
                    font: Font::Files(files),
                    at,
                });
            }
        }
    }

    fn text_size(&mut self, node: &Node) {
        let forms = r#"text-size takes steps, such as { "base": "16/24" }"#;
        for (entry, step) in self.steps(node, "text-size", forms, &TEXT_STEPS) {
            let name = &entry.key;
            let sizes: Option<Vec<f64>> = match &entry.node.value {
                Json::Number(size) => Some(vec![*size]),
                Json::Text(text) => text.split('/').map(meant_number).collect(),
                _ => None,
            };
            let plain = match &entry.node.value {
                Json::Text(text) => text
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || matches!(byte, b'.' | b'/' | b' ')),
                _ => true,
            };
            let right = |size: f64| size as f32 > 0.0 && size <= 1000.0;
            let why = match sizes.as_deref() {
                // CSS takes a line height as a multiple of the size too.
                Some(&[size, times]) if right(size) && times > 0.0 && times * 2.0 < size => {
                    format!(
                        "{name}: the second number is the height of a line in pixels; write \"{size}/{}\"",
                        (size * if times < 4.0 { times } else { 1.5 }).round()
                    )
                }
                Some(&[size, leading]) if plain && right(size) && right(leading) => {
                    self.theme.text.push((
                        TEXT_STEPS[step].to_owned(),
                        TextSize {
                            size: size as f32,
                            leading: Some(leading as f32),
                        },
                    ));
                    continue;
                }
                Some(&[size]) if plain && right(size) => {
                    self.theme.text.push((
                        TEXT_STEPS[step].to_owned(),
                        TextSize {
                            size: size as f32,
                            leading: None,
                        },
                    ));
                    continue;
                }
                Some(&[size, leading]) if right(size) && right(leading) => {
                    format!("{name} is in pixels, without a unit: write \"{size}/{leading}\"")
                }
                Some(&[size]) if right(size) => {
                    format!("{name} is in pixels, without a unit: write {size}")
                }
                _ => format!(
                    "{name} is a size and the height of its line, \"16/24\", or the size alone, 16; not {}",
                    entry.node.shown()
                ),
            };
            self.fault(entry.node.line, why);
        }
    }

    fn radius(&mut self, node: &Node) {
        if !matches!(node.value, Json::Object(_)) {
            let radius = self.number(node, "radius", "a number of pixels", 12.0, LARGEST_RADIUS);
            self.theme
                .radius
                .extend(radius.map(|radius| Radius::All(radius as f32)));
            return;
        }
        let mut steps = Vec::new();
        for (entry, step) in self.steps(node, "radius", "", &RADIUS_STEPS) {
            let what = "a number of pixels";
            if let Some(number) = self.number(&entry.node, &entry.key, what, 12.0, 16384.0) {
                steps.push((RADIUS_STEPS[step].to_owned(), number as f32));
            }
        }
        self.theme.radius.push(Radius::Steps(steps));
    }

    fn ease(&mut self, node: &Node) {
        let forms = r#"ease takes standard, enter and exit, such as { "enter": "ease-out" }"#;
        for (entry, step) in self.steps(node, "ease", forms, &EASES) {
            match &entry.node.value {
                Json::Text(text) if is_easing(text) => {
                    self.theme.ease[step] = Some(text.clone());
                }
                _ => self.fault(
                    entry.node.line,
                    format!(
                        "{} is written as in CSS: \"ease-out\" or \"cubic-bezier(0.2, 0, 0, 1)\", the first and third number from 0 to 1; not {}",
                        entry.key,
                        entry.node.shown()
                    ),
                ),
            }
        }
    }

    fn extends(&mut self, node: &Node) -> Option<(String, usize)> {
        let Json::Text(text) = &node.value else {
            self.theme.broken.insert("extends".to_owned());
            self.fault(
                node.line,
                format!(
                    "extends is the path of a theme file from this one, such as \"./brand.json\", not {}",
                    node.shown()
                ),
            );
            return None;
        };
        const PATH: &str = "extends is the path of a theme file from this one";
        let why = if text.contains("://") {
            r#"extends is a file on this disk, such as "./brand.json", not an address"#.to_owned()
        } else if text.contains('\\') {
            format!(
                r#"write / instead of \ in extends: "{}""#,
                text.replace('\\', "/")
            )
        } else if text.starts_with("./") || text.starts_with("../") {
            return Some((text.clone(), node.line));
        } else if text.trim().is_empty() || text.starts_with('/') {
            format!(r#"{PATH}, such as "./brand.json""#)
        } else {
            let end = if text.ends_with(".json") { "" } else { ".json" };
            format!(r#"{PATH}; did you mean "./{text}{end}"?"#)
        };
        self.theme.broken.insert("extends".to_owned());
        self.fault(node.line, why);
        None
    }
}

/// The text for a `look` that has colors in it, with the first of them as the example.
fn look_inside(look: &str, node: &Node) -> String {
    let first = match &node.value {
        Json::Object(entries) => entries
            .iter()
            .find_map(|entry| Some((entry.key.as_str(), some_color(&entry.node)?))),
        _ => None,
    };
    let example = match first {
        Some((name, color)) => format!(r#""{name}": {{ "{look}": "{}" }}"#, color.hex()),
        None => r##""canvas": { "light": "#faf6f0", "dark": "#161210" }"##.to_owned(),
    };
    format!(r#"the look goes inside the color: "colors": {{ {example} }}"#)
}

fn begins_with_a_word(name: &str) -> Option<String> {
    let (word, rest) = name.split_once('-')?;
    if !WORDS.contains(&word) {
        return None;
    }
    if word == "on" {
        return Some(format!(
            "{name} begins with a word of LingXia's; give it another name"
        ));
    }
    if word == "text" && Role::from_name(rest).is_some() {
        return Some(format!(
            "{name} is already the class of {rest}; give a color of your own another name, such as brand-text"
        ));
    }
    let turned = format!("{rest}-{word}");
    let first = turned.split('-').next().unwrap_or_default();
    let free = is_kebab(&turned)
        && !WORDS.contains(&first)
        && Role::from_name(&turned).is_none()
        && tailwind_class(&turned).is_none();
    let instead = if free {
        format!("turn it round: {turned}")
    } else {
        // `accent-text`: what it is stands at the end.
        let what = rest.rsplit('-').next().unwrap_or(rest);
        format!("give it another name, such as brand-{what}")
    };
    Some(format!("{name} begins with a word of LingXia's; {instead}"))
}

impl Theme {
    /// Writes `top` over this theme: color by color and look by look. A color takes along what is
    /// made from it; a list and a color of one's own are replaced whole.
    pub fn take(&mut self, top: Theme) {
        if top.reset_colors {
            self.colors.retain(|name, _| name == "accent");
            self.again.clear();
            self.automatic.clear();
            self.lists.clear();
        }
        for (name, look) in &top.automatic {
            if let Some(old) = self.colors.get_mut(name) {
                old[*look] = None;
            } else if let Some(fill) = name.strip_prefix("on-")
                && let Some((_, old)) = self.labels.get_mut(fill)
            {
                old[*look] = None;
            }
        }
        for (name, looks) in &top.colors {
            let family = FAMILIES.iter().find(|(first, _)| first == name);
            for made in family.into_iter().flat_map(|(_, made)| *made) {
                for (look, new) in looks.iter().enumerate() {
                    if new.is_some() || top.automatic.contains(&(name.clone(), look)) {
                        self.automatic.remove(&((*made).to_owned(), look));
                        if let Some(old) = self.colors.get_mut(*made) {
                            old[look] = None;
                            self.again.insert(((*made).to_owned(), look));
                        }
                    }
                }
            }
        }
        for (name, looks) in top.colors {
            for (look, paint) in looks.iter().enumerate() {
                if paint.is_some() {
                    self.automatic.remove(&(name.clone(), look));
                }
            }
            self.again.retain(|(made, _)| *made != name);
            overlay(self.colors.entry(name).or_default(), looks);
        }
        for (name, mut lists) in top.lists {
            for look in 0..2 {
                if lists[look].as_ref().is_some_and(Vec::is_empty)
                    && lists[1 - look].is_none()
                    && let Some(old) = self.lists.get(&name)
                {
                    lists[1 - look] = old[1 - look].clone().or_else(|| {
                        old[look].clone().map(|mut list| {
                            for paint in list.iter_mut().flatten() {
                                paint.named = false;
                            }
                            list
                        })
                    });
                }
            }
            self.lists.insert(name, lists);
        }
        for (name, own) in top.own {
            self.labels.remove(&name);
            self.own.insert(name, own);
        }
        for (name, (at, looks)) in top.labels {
            if looks.iter().all(Option::is_none)
                && (0..2).any(|look| top.automatic.contains(&(format!("on-{name}"), look)))
            {
                if self
                    .labels
                    .get(&name)
                    .is_some_and(|(_, old)| old.iter().all(Option::is_none))
                {
                    self.labels.remove(&name);
                }
                continue;
            }
            let label = self.labels.entry(name).or_insert((at, [None, None]));
            label.0 = at;
            overlay(&mut label.1, looks);
        }
        self.automatic.extend(
            top.automatic
                .into_iter()
                .filter(|(name, _)| kind_of(name).is_some()),
        );
        for (slot, face) in self.font.iter_mut().zip(top.font) {
            *slot = face.or(slot.take());
        }
        self.text.extend(top.text);
        for (slot, time) in self.duration.iter_mut().zip(top.duration) {
            *slot = time.or(*slot);
        }
        for (slot, ease) in self.ease.iter_mut().zip(top.ease) {
            *slot = ease.or(slot.take());
        }
        self.radius.extend(top.radius);
        self.glass = top.glass.or(self.glass);
        self.spacing = top.spacing.or(self.spacing);
        self.unreadable |= top.unreadable;
        self.broken.extend(top.broken);
    }
}

/// The path `item` of a font's list names, or why it cannot be a font file.
fn font_file(item: &Node) -> Result<&str, String> {
    let Json::Text(path) = &item.value else {
        return Err(format!(
            "a font file is a path such as \"./fonts/brand.ttf\", not {}",
            item.shown()
        ));
    };
    if path == SYSTEM_FAMILY {
        return Err(format!(
            "\"{SYSTEM_FAMILY}\" stands alone; after the files the system's fonts follow anyway"
        ));
    }
    if !(path.starts_with("./") || path.starts_with("../")) {
        return Err(format!(
            "\"{path}\" is not a file; write \"./…\" or \"../…\", or \"{SYSTEM_FAMILY}\""
        ));
    }
    let name = path.rsplit('/').next().unwrap_or(path);
    let extension = name.rsplit_once('.').map(|(_, end)| end.to_lowercase());
    match extension.as_deref() {
        Some("ttf" | "otf") => Ok(path),
        Some("ttc" | "otc") => Err(format!(
            "{name} holds several fonts; extract the one you need to .ttf or .otf"
        )),
        _ => Err(format!("{name} cannot be used; convert it to .ttf or .otf")),
    }
}

fn overlay(looks: &mut Looks, top: Looks) {
    for (slot, paint) in looks.iter_mut().zip(top) {
        *slot = paint.or(*slot);
    }
}

pub fn read_file(
    root: &Node,
    owner: Owner,
    file: usize,
    faults: &mut Vec<Fault>,
) -> (Theme, Option<(String, usize)>) {
    let mut reader = Reader {
        owner,
        file,
        faults,
        theme: Theme::default(),
    };
    let extends = reader.file(root);
    if reader.theme.reset_colors {
        for name in GROUNDS {
            if name == "shell" && owner == Owner::Lxapp {
                continue;
            }
            let looks = reader.theme.colors.get(name).copied().unwrap_or_default();
            for (look, paint) in looks.iter().enumerate() {
                if paint.is_none() {
                    reader.theme.automatic.insert((name.to_owned(), look));
                }
            }
        }
    }
    (reader.theme, extends)
}
