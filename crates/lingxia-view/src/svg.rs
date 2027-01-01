//! An SVG nobody vouches for: parsed only once what it draws is counted. usvg draws a pattern, a
//! mask or a marker again at every reference and recurses into a ring of them, so a few hundred
//! bytes could take every gigabyte there is, or the stack.
mod budget;
mod draw;
mod outline;

pub use draw::Picture;

use crate::scene::image::{ImageError, ImageErrorCode};
use outline::{Outline, Place};
use roxmltree::Node;
use simplecss::{DeclarationTokenizer, StyleSheet};
use std::{
    cell::Cell,
    collections::{HashMap, HashSet},
};

/// The costs, in roughly the bytes usvg takes; what only takes time counts one for 10 ns.
const ELEMENT: u64 = 1_000;
/// An element of something usvg keeps, which it only visits again.
const VISIT: u64 = 60;
/// A character of a value, read.
const BYTE: u64 = 2;
/// A line of a path, and a curve, without its stroke.
const LINE: u64 = 10;
const CURVE: u64 = 30;
/// An attribute in usvg's list of them. A copy shares the text of one the file spells out.
const ATTRIBUTE: u64 = 60;
/// How many inherited bytes a shape reads again for the cost of one.
const INHERITED: u64 = 8;
/// A look at another element while a selector is matched.
const STEP: u64 = 5;
/// What a document may cost beyond being read and drawn once. Every kind of document measured at
/// this limit parses in at most 2.4 s, with at most 220 MB in use, on an Apple M1.
const LIMIT: u64 = 200_000_000;
/// The elements a document may have: usvg takes no more.
const ELEMENTS: u32 = 1_000_000;
/// See [`parse`].
const DEPTH: usize = 96;
const DEFINITION_DEPTH: usize = 5;

/// Parses `svg`, refusing one that is nested too deeply, or grows past a budget as its
/// references are followed.
///
/// The depth counts along references, added up: 1 for every element inside another, 2 for the
/// target of a `use` and 5 for what a pattern, gradient, mask, clip path, marker, filter or
/// `feImage` draws. The most is 96: 94 groups in each other, 18 patterns, 31 copies. usvg and
/// [`crate::renderer::svg_raster`] then parse, draw and drop any document on less than 512 KB of stack, in a debug build
/// too, measured for every kind; the smallest thread that parses has 1 MB.
pub fn parse(svg: &[u8], options: &usvg::Options) -> Result<usvg::Tree, ImageError> {
    let text = std::str::from_utf8(svg).map_err(invalid)?;
    readable(text)?;
    // As usvg reads it: some drawing programs declare their namespaces as entities.
    let reading = roxmltree::ParsingOptions {
        allow_dtd: true,
        nodes_limit: ELEMENTS,
        ..Default::default()
    };
    let document = roxmltree::Document::parse_with_options(text, reading).map_err(invalid)?;
    Drawing::of(&document, options.style_sheet.as_deref())?;
    usvg::Tree::from_xmltree(&document, options).map_err(invalid)
}

fn invalid(error: impl std::fmt::Display) -> ImageError {
    ImageError::new(ImageErrorCode::Decode, error.to_string())
}

fn too_large(why: &str) -> ImageError {
    ImageError::new(
        ImageErrorCode::TooLarge,
        format!("the SVG is refused: {why}"),
    )
}

/// Refuses what the XML parser itself would choke on: it puts in an entity wherever the text
/// names it, holds every attribute of an element against the ones before, and lists for every
/// element that declares a namespace all that apply to it.
fn readable(text: &str) -> Result<(), ImageError> {
    let entities = Entities::of(text);
    if entities.growth > crate::protocol::limits::IMAGE_BYTES as u64 {
        return Err(too_large(
            "its entities expand to more than a file may hold",
        ));
    }
    let attributes = |tag: &str| {
        let mut quote = None;
        let mut names = 0;
        for byte in tag.bytes() {
            match (byte, quote) {
                (b'"' | b'\'', None) => quote = Some(byte),
                (_, Some(open)) if byte == open => quote = None,
                (b'>', None) => break,
                (b'=', None) => names += 1,
                _ => {}
            }
        }
        names
    };
    if text.split('<').any(|tag| attributes(tag) > 1000) {
        return Err(too_large("an element has over 1000 attributes"));
    }
    let mut times = 0;
    let mut prefixes = HashSet::new();
    for (at, _) in text.match_indices("xmlns") {
        times += if entities.at.contains(&at) {
            entities.names
        } else {
            1
        };
        prefixes.insert(text[at..].split(['=', ' ', '\t', '\r', '\n']).next());
    }
    if times.saturating_mul(prefixes.len() as u64) > 20_000_000 {
        return Err(too_large("it declares too many namespaces"));
    }
    Ok(())
}

/// The entities a document declares.
struct Entities {
    at: std::ops::Range<usize>,
    /// How often one of them is put in, at most.
    names: u64,
    /// The most text they can become.
    growth: u64,
}

impl Entities {
    fn of(text: &str) -> Self {
        let (Some(first), Some(last)) = (text.find("<!ENTITY"), text.rfind("<!ENTITY")) else {
            return Self {
                at: 0..0,
                names: 0,
                growth: 0,
            };
        };
        let value = text[last..].find(['"', '\'']).and_then(|open| {
            let (quote, value) = text[last + open..].split_at(1);
            Some(last + open + 1 + value.find(quote)?)
        });
        let at = first..value.unwrap_or(text.len());
        let named = |text: &str| {
            let own = ["#", "amp;", "lt;", "gt;", "quot;", "apos;"];
            let names = text.split('&').skip(1);
            names
                .filter(|name| !own.iter().any(|own| name.starts_with(own)))
                .count() as u64
        };
        // The parser lets one name pull in 255 further ones.
        let nested = if named(&text[at.clone()]) > 0 { 256 } else { 1 };
        let names = named(text) * nested;
        Self {
            growth: names.saturating_mul(at.len() as u64),
            names,
            at,
        }
    }
}

/// What reading a style sheet or a `style` attribute takes: the parser counts the lines up to
/// every declaration, and gives every selector of a list declarations of its own.
fn reading(css: &str) -> u64 {
    let count = |text: &str, one: char| text.matches(one).count() as u64;
    let rules = count(css, '{');
    let declarations = count(css, ';') + rules + 1;
    let selectors = css
        .split('{')
        .map(|part| count(part, ','))
        .max()
        .unwrap_or(0);
    let copies = (80 * selectors).saturating_mul(declarations);
    copies.saturating_add((css.len() as u64).saturating_mul(rules + declarations) / 25)
}

/// What an element is to usvg; `Unknown` is left out with all it holds.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Tag {
    Unknown,
    Group,
    Symbol,
    Use,
    Shape,
    Image,
    Text,
    Pattern,
    Gradient,
    Clip,
    Mask,
    Filter,
    FeImage,
    Marker,
    Other,
}

impl Tag {
    fn of(node: Node) -> Self {
        const SVG: &str = "http://www.w3.org/2000/svg";
        if !node.is_element() || !matches!(node.tag_name().namespace(), None | Some(SVG)) {
            return Self::Unknown;
        }
        match node.tag_name().name() {
            "style" => Self::Unknown,
            "g" | "a" | "svg" | "switch" => Self::Group,
            "symbol" => Self::Symbol,
            "use" => Self::Use,
            "path" | "rect" | "circle" | "ellipse" | "line" | "polyline" | "polygon" => Self::Shape,
            "image" => Self::Image,
            "text" | "tspan" | "tref" | "textPath" => Self::Text,
            "pattern" => Self::Pattern,
            "linearGradient" | "radialGradient" => Self::Gradient,
            "clipPath" => Self::Clip,
            "mask" => Self::Mask,
            "filter" => Self::Filter,
            "feImage" => Self::FeImage,
            "marker" => Self::Marker,
            _ => Self::Other,
        }
    }
}

/// The properties that name a definition. The first five are inherited.
const PROPERTIES: [&str; 8] = [
    "fill",
    "stroke",
    "marker-start",
    "marker-mid",
    "marker-end",
    "clip-path",
    "mask",
    "filter",
];
const FILL: usize = 0;
const STROKE: usize = 1;
const MARKERS: std::ops::Range<usize> = 2..5;
const MARKER_MID: usize = 3;
const CLIP: usize = 5;
const MASK: usize = 6;
const FILTER: usize = 7;

enum Value<'a> {
    /// The parent's, for a property that is not inherited.
    Inherit,
    /// The fill or the stroke of the `use` or the shape this is drawn for.
    Context(usize),
    Names(Vec<&'a str>),
    /// `none`, for a fill or a stroke.
    Nothing,
}

impl<'a> Value<'a> {
    fn of(property: usize, text: &'a str) -> Option<Self> {
        if text == "inherit" {
            return (property >= CLIP).then_some(Self::Inherit);
        }
        Some(match property {
            FILL | STROKE => match svgtypes::Paint::from_str(text) {
                Ok(svgtypes::Paint::FuncIRI(name, _)) => Self::Names(vec![name]),
                Ok(svgtypes::Paint::ContextFill) => Self::Context(FILL),
                Ok(svgtypes::Paint::ContextStroke) => Self::Context(STROKE),
                Ok(svgtypes::Paint::None) => Self::Nothing,
                _ => Self::Names(Vec::new()),
            },
            FILTER => Self::Names(
                svgtypes::FilterValueListParser::from(text)
                    .flatten()
                    .filter_map(|value| match value {
                        svgtypes::FilterValue::Url(name) => Some(name),
                        _ => None,
                    })
                    .collect(),
            ),
            _ => Self::Names(
                svgtypes::FuncIRI::from_str(text)
                    .iter()
                    .map(|name| name.0)
                    .collect(),
            ),
        })
    }
}

struct Element<'a> {
    node: Node<'a, 'a>,
    tag: Tag,
    /// Every copy of it in usvg's document.
    copied: u64,
    /// Matching the style sheet, again for every copy.
    styled: u64,
    /// Drawing it: its values read, its path turned into points.
    drawn: u64,
    /// The bytes of its values, which every shape below reads again where it inherits them.
    declared: u64,
    /// Property, whether `!important`, value.
    values: Vec<(usize, bool, Value<'a>)>,
    /// Of its radii, of the sizes a relative length inside it is relative to, of its stroke's
    /// width and of its position.
    radius: Reach,
    size: Reach,
    width: Reach,
    at: Reach,
    place: Place,
    /// The shorter side of its `viewBox`, which is stretched to its size.
    view_box: Option<f64>,
    outline: Outline,
    /// The points of a path or polygon a marker may stand on.
    points: usize,
}

/// The greatest length among some attributes, absolute and relative.
#[derive(Clone, Copy, Default)]
struct Reach {
    pixels: f64,
    times: f64,
}

impl Reach {
    fn add(&mut self, text: &str) {
        use svgtypes::LengthUnit as Unit;
        let Ok(length) = text.parse::<svgtypes::Length>() else {
            // A `font-size` such as `larger`.
            self.times = self.times.max(2.0);
            return;
        };
        let number = length.number.abs();
        let pixels = match length.unit {
            Unit::Em | Unit::Ex => return self.times = self.times.max(number),
            Unit::Percent => return self.times = self.times.max(number / 100.0),
            Unit::None | Unit::Px => 1.0,
            Unit::Pt => 96.0 / 72.0,
            Unit::Pc => 16.0,
            Unit::Mm => 96.0 / 25.4,
            Unit::Cm => 96.0 / 2.54,
            Unit::In => 96.0,
        };
        self.pixels = self.pixels.max(number * pixels);
    }

    fn of(&self, relative_to: f64) -> f64 {
        self.pixels.max(self.times * relative_to)
    }
}

/// The curves usvg cuts an arc of this radius into: 4 for one on a page, a million for `1e37`.
fn curves(radius: f64) -> u64 {
    (radius * 11.2).powf(1.0 / 6.0).ceil().max(4.0) as u64
}

impl<'a> Element<'a> {
    fn of(node: Node<'a, 'a>, sheet: &StyleSheet<'a>, left: &mut u64) -> Result<Self, ImageError> {
        let mut element = Self {
            node,
            tag: Tag::of(node),
            copied: ELEMENT,
            styled: 0,
            drawn: ELEMENT,
            declared: 0,
            values: Vec::new(),
            radius: Reach::default(),
            size: Reach::default(),
            width: Reach::default(),
            at: Reach::default(),
            place: Place::default(),
            view_box: None,
            outline: Outline::default(),
            points: 16,
        };
        if let Some(text) = node.text().filter(|_| node.is_text()) {
            element.copied = BYTE * text.len() as u64;
            element.drawn = element.copied;
        }
        if element.tag == Tag::Unknown {
            return Ok(element);
        }
        for attribute in node.attributes() {
            let text = attribute.value();
            element.copied += ATTRIBUTE;
            match attribute.name() {
                name @ ("d" | "points") => {
                    let read = if name == "d" {
                        Outline::path(text)
                    } else {
                        Outline::polygon(text)
                    };
                    let cost;
                    (element.outline, element.points, cost) = read;
                    element.drawn += cost;
                }
                "r" | "rx" | "ry" => element.radius.add(text),
                "x" | "y" | "cx" | "cy" => element.at.add(text),
                "width" | "height" | "font-size" => element.size.add(text),
                "viewBox" => {
                    let numbers = svgtypes::NumberListParser::from(text).flatten();
                    let numbers: Vec<f64> = numbers.map(f64::abs).take(4).collect();
                    let most = numbers
                        .iter()
                        .fold(0.0, |most: f64, number| most.max(*number));
                    element.size.pixels = element.size.pixels.max(most);
                    if let [.., wide, high] = numbers[..] {
                        element.view_box = Some(wide.min(high)).filter(|side| *side > 0.0);
                    }
                }
                _ => {}
            }
            element.drawn += BYTE * text.len() as u64;
            if !matches!(attribute.name(), "d" | "points") {
                element.value(attribute.name(), text);
            }
            let property = PROPERTIES.iter().position(|name| *name == attribute.name());
            if let Some(property) = property
                && !element.values.iter().any(|value| value.0 == property)
                && let Some(value) = Value::of(property, attribute.value())
            {
                element.values.push((property, false, value));
            }
        }
        let steps = Cell::new(0);
        for rule in &sheet.rules {
            let matched = Matched {
                node,
                steps: &steps,
                left: *left,
                from: 0,
            };
            if rule.selector.matches(&matched) {
                for declaration in &rule.declarations {
                    element.declare(declaration);
                }
            }
        }
        spend(left, steps.get())?;
        element.styled += sheet.rules.len() as u64 + steps.get();
        let style = node.attribute("style").unwrap_or_default();
        spend(left, reading(style))?;
        element.styled += reading(style);
        for declaration in DeclarationTokenizer::from(style) {
            element.declare(&declaration);
        }
        Ok(element)
    }

    fn value(&mut self, name: &str, value: &str) {
        let bytes = value.len() as u64;
        match name {
            // Every shape gets the numbers of its own.
            "stroke-dasharray" => self.declared += 4 * INHERITED * bytes,
            // `blur(1)` alone is a filter with its primitives.
            "filter" => self.drawn += 40 * bytes,
            "transform" | "patternTransform" => self.place = Place::of(value),
            "stroke-width" => {
                self.width.add(value);
                self.declared += bytes;
            }
            _ => self.declared += bytes,
        }
    }

    fn declare(&mut self, declaration: &simplecss::Declaration<'a>) {
        let bytes = BYTE * declaration.value.len() as u64;
        self.copied += ATTRIBUTE + bytes;
        self.drawn += bytes;
        self.value(declaration.name, declaration.value);
        if declaration.name == "font-size" || declaration.name == "font" {
            declaration
                .value
                .split(' ')
                .for_each(|part| self.size.add(part));
        }
        let named = PROPERTIES.iter().position(|name| *name == declaration.name);
        let properties = match (declaration.name, named) {
            ("marker", _) => MARKERS,
            (_, Some(property)) => property..property + 1,
            _ => return,
        };
        for property in properties {
            let held = self.values.iter().position(|value| value.0 == property);
            if held.is_some_and(|held| self.values[held].1) {
                continue;
            }
            if let Some(held) = held {
                self.values.swap_remove(held);
            }
            if let Some(value) = Value::of(property, declaration.value) {
                self.values.push((property, declaration.important, value));
            }
        }
    }
}

/// An element as a selector sees it, counting how long that takes: a selector tries every ancestor
/// for every part, and recurses from each one that fits to the next.
struct Matched<'a, 'b> {
    node: Node<'a, 'a>,
    steps: &'b Cell<u64>,
    left: u64,
    /// How many elements it came from the one being matched.
    from: usize,
}

impl<'a> Matched<'a, '_> {
    fn step(&self, steps: usize) {
        let cost = STEP.saturating_mul(steps as u64);
        self.steps.set(self.steps.get().saturating_add(cost));
    }

    fn at(&self, node: Option<Node<'a, 'a>>) -> Option<Self> {
        let from = self.from + 1;
        self.step(if from > 2 * DEPTH { usize::MAX } else { 1 });
        let node = node.filter(|_| self.steps.get() <= self.left)?;
        Some(Self {
            node,
            from,
            ..*self
        })
    }
}

impl simplecss::Element for Matched<'_, '_> {
    fn parent_element(&self) -> Option<Self> {
        self.at(self.node.parent_element())
    }

    fn prev_sibling_element(&self) -> Option<Self> {
        self.at(self.node.prev_sibling_element())
    }

    fn has_local_name(&self, name: &str) -> bool {
        self.node.tag_name().name() == name
    }

    fn attribute_matches(&self, name: &str, operator: simplecss::AttributeOperator) -> bool {
        self.step(self.node.attributes().len() / 8);
        self.node
            .attribute(name)
            .is_some_and(|value| operator.matches(value))
    }

    fn pseudo_class_matches(&self, class: simplecss::PseudoClass) -> bool {
        matches!(class, simplecss::PseudoClass::FirstChild)
            && self.node.prev_sibling_element().is_none()
    }
}

/// What an element is drawn with.
#[derive(Clone, Copy, Default)]
struct Scope {
    /// The element whose value of each property applies here.
    given: [Option<usize>; 8],
    /// Which of them were set inside the definition being drawn.
    inside: u8,
    /// The definitions `context-fill` and `context-stroke` stand for.
    context: [Option<usize>; 2],
    /// The bytes of the values it inherits: read again at every shape.
    inherited: u64,
    /// The most pixels an `em` or `100%` can stand for.
    size: f64,
    /// Of the stroke.
    width: f64,
    place: Place,
    in_clip: bool,
    /// The `use` this is a copy for.
    used: Option<usize>,
}

/// A definition being drawn.
struct Open {
    target: usize,
    /// The one whose children are drawn: `target`, or one its `href` leads to.
    content: usize,
    property: usize,
    /// Whether the reference is written inside the definition before it.
    inside: bool,
}

/// How much of a definition usvg does again.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Again {
    /// All of it.
    Convert,
    /// Copies what it converted, sharing the paths and pictures.
    Copy,
    Visit,
}

/// usvg's own document, where every `use` holds a copy of its target.
#[derive(Default)]
struct Copies {
    elements: u64,
    /// The elements of a definition with what is copied into it.
    sizes: HashMap<usize, u64>,
    /// How often one definition names another of its kind.
    names: HashMap<(usize, usize), u64>,
    within: Vec<usize>,
}

impl Copies {
    /// What usvg takes to look for definitions that name themselves or each other: for every
    /// name in one it reads the other, and it begins again after each it finds.
    fn search(&self) -> u64 {
        let size = |id: &usize| self.sizes.get(id).copied().unwrap_or(1);
        let (mut read, mut found) = (self.elements, 1);
        for ((holder, named), times) in &self.names {
            read = read.saturating_add(times.saturating_mul(size(named)));
            if self.names.contains_key(&(*named, *holder)) {
                found += times;
            }
        }
        read.saturating_mul(found)
    }
}

struct Drawing<'a> {
    elements: Vec<Element<'a>>,
    /// usvg looks the target of a `use` up by the first element of a name, any other by the last.
    first: HashMap<&'a str, usize>,
    last: HashMap<&'a str, usize>,
    left: u64,
    open: Vec<Open>,
    converted: HashSet<usize>,
    again: Again,
    /// The gradients and patterns there are, one for every shape that takes them to its own size.
    servers: u64,
    /// The greatest coordinate of all shapes, for what is drawn in units of a shape's size.
    far: f64,
}

impl<'a> Drawing<'a> {
    /// Walks everything usvg will, spending [`LIMIT`].
    fn of(
        document: &'a roxmltree::Document<'a>,
        injected: Option<&'a str>,
    ) -> Result<(), ImageError> {
        let mut left = LIMIT;
        let styles = document.descendants().filter(|node| {
            node.has_tag_name("style") && matches!(node.attribute("type"), None | Some("text/css"))
        });
        let styles = styles.filter_map(|style| style.text());
        let styles: Vec<&str> = injected.into_iter().chain(styles).collect();
        let rules: usize = styles.iter().map(|css| css.matches('{').count()).sum();
        // The parser sorts all rules again after each.
        let sorting = (styles.len() * rules) as u64;
        let read: u64 = styles.iter().map(|css| reading(css)).sum();
        spend(&mut left, sorting + read)?;
        let mut sheet = StyleSheet::new();
        for style in styles {
            sheet.parse_more(style);
        }
        // Every element is held against every rule, before anything of it is known.
        let all = document.descendants().filter(Node::is_element).count();
        spend(&mut left, sheet.rules.len() as u64 * all as u64)?;
        let (mut first, mut last) = (HashMap::new(), HashMap::new());
        let mut elements: Vec<Element> = Vec::new();
        let mut depths = Vec::new();
        for (index, node) in document.descendants().enumerate() {
            let depth = node
                .parent()
                .map_or(0, |parent| depths[parent.id().get_usize()] + 1);
            deep(depth)?;
            depths.push(depth);
            let element = Element::of(node, &sheet, &mut left)?;
            if let Some(id) = node.attribute("id") {
                first.entry(id).or_insert(index);
                if element.tag != Tag::Unknown {
                    last.insert(id, index);
                }
            }
            elements.push(element);
        }
        // Once into usvg's document and once drawn is free, up to twice as much again.
        let once: u64 = elements.iter().map(|at| at.copied + at.drawn).sum();
        let far = elements
            .iter()
            .map(|at| at.outline.far + at.at.pixels + at.size.pixels + at.radius.pixels)
            .fold(1.0, f64::max);
        let mut drawing = Drawing {
            elements,
            far,
            first,
            last,
            left: left + once.min(2 * LIMIT),
            open: Vec::new(),
            converted: HashSet::new(),
            again: Again::Convert,
            servers: 0,
        };
        let mut copies = Copies::default();
        for node in document.root().children() {
            drawing.copy(node, None, &mut copies, 1)?;
        }
        drawing.spend(copies.search())?;
        for node in document.root().children() {
            drawing.draw(node, Scope::default(), 1)?;
        }
        Ok(())
    }

    fn spend(&mut self, cost: u64) -> Result<(), ImageError> {
        spend(&mut self.left, cost)
    }

    fn copy(
        &mut self,
        node: Node<'a, 'a>,
        used: Option<usize>,
        copies: &mut Copies,
        depth: usize,
    ) -> Result<(), ImageError> {
        let index = node.id().get_usize();
        let element = &self.elements[index];
        let (tag, cost) = (element.tag, element.copied + element.styled);
        self.spend(cost)?;
        if tag == Tag::Unknown {
            return Ok(());
        }
        deep(depth)?;
        let before = copies.elements;
        copies.elements += 1;
        let defines = matches!(tag, Tag::Pattern | Tag::Clip | Tag::Mask | Tag::Filter);
        if defines {
            copies.within.push(index);
        }
        for (_, _, value) in &self.elements[index].values {
            let Value::Names(names) = value else { continue };
            for named in names.iter().filter_map(|name| self.last.get(name)) {
                let kind = self.elements[*named].tag;
                let holders = copies.within.iter();
                for &holder in holders.filter(|&&holder| self.elements[holder].tag == kind) {
                    *copies.names.entry((holder, *named)).or_default() += 1;
                }
            }
        }
        if tag == Tag::Use {
            if let Some(target) = self.used(index, used)? {
                self.copy(self.elements[target].node, Some(index), copies, depth + 2)?;
            }
            return Ok(());
        }
        for child in node.children() {
            self.copy(child, used, copies, depth + 1)?;
        }
        if defines {
            copies.within.pop();
            copies.sizes.insert(index, copies.elements - before);
        }
        if tag == Tag::Text && node.tag_name().name() == "tref" {
            // The text of its target, which usvg looks for from the top of the document.
            self.spend(self.elements.len() as u64)?;
            if let Some(&target) = self.href(node).and_then(|name| self.first.get(name)) {
                let text = self.elements[target].node.descendants();
                self.spend(
                    text.map(|node| self.elements[node.id().get_usize()].copied)
                        .sum(),
                )?;
            }
        }
        Ok(())
    }

    fn href(&self, node: Node<'a, 'a>) -> Option<&'a str> {
        const XLINK: &str = "http://www.w3.org/1999/xlink";
        let named = |namespace: Option<&str>| {
            let mut attributes = node.attributes();
            attributes.find(|at| at.name() == "href" && at.namespace() == namespace)
        };
        let link = named(None).or_else(|| named(Some(XLINK)))?;
        svgtypes::IRI::from_str(link.value())
            .ok()
            .map(|name| name.0)
    }

    /// The target of a `use`, itself a copy for `used`; usvg drops the ones that hold themselves.
    fn used(&mut self, index: usize, used: Option<usize>) -> Result<Option<usize>, ImageError> {
        let target = |this: &Self, index: usize| {
            let name = this.href(this.elements[index].node)?;
            this.first.get(name).copied()
        };
        let Some(link) = target(self, index) else {
            return Ok(None);
        };
        if link == index || Some(link) == used || self.elements[link].tag == Tag::Unknown {
            return Ok(None);
        }
        let inner = self.elements[link].node.descendants().skip(1);
        let inner: Vec<usize> = inner.map(|node| node.id().get_usize()).collect();
        self.spend(VISIT * inner.len() as u64)?;
        let holds = inner.into_iter().any(|inner| {
            self.elements[inner].tag == Tag::Use
                && target(self, inner).is_some_and(|target| target == index || target == link)
        });
        Ok((!holds).then_some(link))
    }

    /// The scope of an element where it stands in the file, as a definition is drawn.
    fn scope(&self, index: usize) -> Scope {
        let mut scope = Scope::default();
        let above: Vec<usize> = self.elements[index]
            .node
            .ancestors()
            .map(|node| node.id().get_usize())
            .collect();
        for &above in above.iter().rev() {
            scope.inside = 0;
            scope = self.enter(scope, above);
        }
        scope
    }

    fn enter(&self, above: Scope, index: usize) -> Scope {
        let mut scope = above;
        scope.size = above
            .size
            .max(self.elements[index].size.of(above.size.max(100.0)));
        let width = self.elements[index].width.of(scope.size);
        if width > 0.0 {
            scope.width = width;
        }
        scope.place = self.place(above.place, index, scope.size);
        scope.given[CLIP..].fill(None);
        for (property, _, value) in &self.elements[index].values {
            scope.given[*property] = match value {
                Value::Inherit => above.given[*property],
                _ => Some(index),
            };
            scope.inside |= 1 << property;
        }
        scope
    }

    /// Where the inside of an element is drawn.
    fn place(&self, above: Place, index: usize, size: f64) -> Place {
        let element = &self.elements[index];
        let mut place = above.then(element.place).then(Place {
            scale: 1.0,
            moved: element.at.of(size),
        });
        if let Some(side) = element.view_box {
            place = place.then(Place {
                scale: size / side,
                moved: 0.0,
            });
        }
        place
    }

    /// What the stroke of a shape takes, if it has one.
    fn stroke(&self, scope: &Scope, index: usize) -> Result<u64, ImageError> {
        if matches!(self.value(scope, STROKE), None | Some(Value::Nothing)) {
            return Ok(0);
        }
        let element = &self.elements[index];
        let outline = match element.outline {
            outline if outline.is_empty() => outline.with_circle(element.radius.of(scope.size)),
            outline => outline,
        };
        let (cost, bytes) = outline.stroke(scope.place, scope.width.max(1.0));
        if bytes > LIMIT {
            return Err(too_large("the stroke of a path comes to too much"));
        }
        Ok(cost)
    }

    fn value(&self, scope: &Scope, property: usize) -> Option<&Value<'a>> {
        let mut values = self.elements[scope.given[property]?].values.iter();
        let value = values.find(|value| value.0 == property)?;
        Some(&value.2)
    }

    /// The definitions a property names here.
    fn named(&self, scope: &Scope, property: usize) -> Vec<usize> {
        match self.value(scope, property) {
            Some(Value::Names(names)) => names
                .iter()
                .filter_map(|name| self.last.get(name).copied())
                .collect(),
            Some(Value::Context(paint)) => scope.context[*paint].into_iter().collect(),
            _ => Vec::new(),
        }
    }

    /// What `context-fill` and `context-stroke` stand for in what is drawn for this element.
    fn context(&self, scope: &Scope) -> [Option<usize>; 2] {
        [FILL, STROKE].map(|paint| self.named(scope, paint).first().copied())
    }

    fn draw(&mut self, node: Node<'a, 'a>, above: Scope, depth: usize) -> Result<(), ImageError> {
        let index = node.id().get_usize();
        let tag = self.elements[index].tag;
        if node.is_text() {
            return self.spend(self.elements[index].drawn);
        }
        if !matches!(
            tag,
            Tag::Group | Tag::Use | Tag::Shape | Tag::Image | Tag::Text
        ) {
            return Ok(());
        }
        deep(depth)?;
        let mut scope = self.enter(above, index);
        scope.inherited += self.elements[index].declared;
        self.spend(match self.again {
            Again::Convert => {
                let element = &self.elements[index];
                let curves = curves(element.radius.of(scope.size));
                element.drawn + scope.inherited / INHERITED + CURVE * curves
            }
            Again::Copy => ELEMENT,
            Again::Visit => VISIT,
        })?;
        if tag == Tag::Shape && self.again == Again::Convert && !scope.in_clip {
            self.spend(self.stroke(&scope, index)?)?;
        }
        match tag {
            Tag::Use => {
                if let Some(link) = self.used(index, scope.used)? {
                    let mut inner = scope;
                    inner.used = Some(index);
                    inner.context = self.context(&scope);
                    let link = self.elements[link].node;
                    if self.elements[link.id().get_usize()].tag == Tag::Symbol {
                        let inner = self.enter(inner, link.id().get_usize());
                        for child in link.children() {
                            self.draw(child, inner, depth + 2)?;
                        }
                    } else {
                        self.draw(link, inner, depth + 2)?;
                    }
                }
            }
            Tag::Group | Tag::Text => {
                for child in node.children() {
                    self.draw(child, scope, depth + 1)?;
                }
            }
            _ => {}
        }
        if scope.in_clip {
            return self.refer(&scope, CLIP, depth);
        }
        if matches!(tag, Tag::Use | Tag::Shape | Tag::Text) {
            self.refer(&scope, FILL, depth)?;
            self.refer(&scope, STROKE, depth)?;
        }
        if tag == Tag::Shape {
            let mut marked = scope;
            marked.context = self.context(&scope);
            // On a point of the path, as large as its stroke is wide.
            marked.place = scope.place.then(Place {
                scale: scope.width.max(1.0),
                moved: self.elements[index].outline.far,
            });
            for marker in MARKERS {
                if self.named(&scope, marker).is_empty() {
                    continue;
                }
                // One at each end, and one at every point between.
                let points = if marker == MARKER_MID {
                    self.elements[index].points
                } else {
                    1
                };
                for _ in 0..points {
                    self.refer(&marked, marker, depth)?;
                }
            }
        }
        for property in [CLIP, MASK, FILTER] {
            self.refer(&scope, property, depth)?;
        }
        Ok(())
    }

    /// Draws what `property` names here.
    fn refer(&mut self, scope: &Scope, property: usize, depth: usize) -> Result<(), ImageError> {
        let owner = scope.given[property];
        let inside = scope.inside & 1 << property != 0;
        for target in self.named(scope, property) {
            let tag = self.elements[target].tag;
            let fits = match property {
                FILL | STROKE => matches!(tag, Tag::Pattern | Tag::Gradient),
                CLIP => tag == Tag::Clip,
                MASK => tag == Tag::Mask,
                FILTER => tag == Tag::Filter,
                _ => tag == Tag::Marker,
            };
            if !fits {
                continue;
            }
            if let Some(at) = self.open.iter().position(|open| open.target == target) {
                // usvg stops at a marker while it draws, and the context is converted already.
                let ends = MARKERS.contains(&property)
                    || matches!(self.value(scope, property), Some(Value::Context(_)))
                    || self.cut(at, property, inside, owner);
                if ends {
                    continue;
                }
                return Err(ImageError::new(
                    ImageErrorCode::Decode,
                    "the SVG is refused: a definition draws itself without end",
                ));
            }
            self.define(target, property, inside, scope, depth + DEFINITION_DEPTH)?;
        }
        Ok(())
    }

    /// Whether usvg drops this reference back to the open definition `at` before it draws: it does
    /// for one that names itself, for two that name each other by the same property, and for an
    /// element that a filter draws and that has this filter.
    fn cut(&self, at: usize, property: usize, inside: bool, owner: Option<usize>) -> bool {
        let last = self.open.len() - 1;
        let (named, holder) = (&self.open[at], &self.open[last]);
        if property == FILTER {
            return named.content == named.target
                && last == at + 1
                && holder.property == FILTER
                && Some(holder.target) == owner;
        }
        let mut above = owner
            .iter()
            .flat_map(|&owner| self.elements[owner].node.ancestors());
        if above.any(|node| node.id().get_usize() == named.target) {
            return true;
        }
        if named.content != named.target {
            return false;
        }
        inside
            && (last == at
                || last == at + 1
                    && holder.property == property
                    && holder.inside
                    && holder.content == holder.target)
    }

    /// What usvg does with a definition it converted before. It keeps the ones that do not depend
    /// on what they are drawn for.
    fn repeated(&self, target: usize) -> Again {
        let Element { node, tag, .. } = &self.elements[target];
        let is = |units: &str, value: &str| node.attribute(units) == Some(value);
        let (user, bounds) = ("userSpaceOnUse", "objectBoundingBox");
        let kept = match tag {
            Tag::Pattern => is("patternUnits", user) && !is("patternContentUnits", bounds),
            Tag::Clip => !is("clipPathUnits", bounds),
            Tag::Mask => is("maskUnits", user) && !is("maskContentUnits", bounds),
            Tag::Filter => is("filterUnits", user) && !is("primitiveUnits", bounds),
            _ => false,
        };
        match tag {
            _ if kept => Again::Visit,
            Tag::Pattern | Tag::Gradient => Again::Copy,
            _ => Again::Convert,
        }
    }

    fn define(
        &mut self,
        target: usize,
        property: usize,
        inside: bool,
        from: &Scope,
        depth: usize,
    ) -> Result<(), ImageError> {
        deep(depth)?;
        let tag = self.elements[target].tag;
        let before = self.again;
        if !self.converted.insert(target) {
            self.again = before.max(self.repeated(target));
        }
        self.spend(if self.again == Again::Visit {
            VISIT
        } else {
            ELEMENT
        })?;
        if matches!(tag, Tag::Pattern | Tag::Gradient) && self.again != Again::Visit {
            // usvg looks each new one up in the list of all.
            self.servers += 1;
            self.spend(self.servers / 50)?;
        }
        // The first of these with children is drawn, but every one is asked for what it leaves out.
        let mut contents = vec![target];
        if matches!(tag, Tag::Pattern | Tag::Gradient | Tag::Filter) {
            while let Some(&next) = self
                .href(self.elements[contents[contents.len() - 1]].node)
                .and_then(|name| self.last.get(name))
                .filter(|&&next| next != target && next != contents[contents.len() - 1])
                .filter(|&&next| self.elements[next].tag == tag)
            {
                self.spend(ELEMENT)?;
                contents.push(next);
            }
        }
        let boxed = contents.iter().any(|&content| {
            let node = self.elements[content].node;
            let units = ["patternContentUnits", "maskContentUnits", "clipPathUnits"];
            let mut units = units.iter().map(|units| node.attribute(*units));
            units.any(|units| units == Some("objectBoundingBox"))
        });
        let place = from.place.then(Place {
            scale: if boxed { self.far } else { 1.0 },
            moved: 0.0,
        });
        for content in contents {
            let mut scope = self.scope(content);
            scope.place = self.place(place, content, scope.size);
            scope.in_clip = tag == Tag::Clip;
            scope.context = from.context;
            self.open.push(Open {
                target,
                content,
                property,
                inside,
            });
            for child in self.elements[content].node.children() {
                match tag {
                    Tag::Gradient | Tag::Filter => self.part(child, depth)?,
                    _ => self.draw(child, scope, depth)?,
                }
            }
            if matches!(tag, Tag::Clip | Tag::Mask) {
                self.refer(&scope, property, depth)?;
            }
            self.open.pop();
        }
        self.again = before;
        Ok(())
    }

    /// A gradient's stop or a filter's primitive, with what it holds.
    fn part(&mut self, node: Node<'a, 'a>, depth: usize) -> Result<(), ImageError> {
        deep(depth)?;
        let index = node.id().get_usize();
        self.spend(match self.again {
            Again::Convert => self.elements[index].drawn,
            Again::Copy => ELEMENT,
            Again::Visit => VISIT,
        })?;
        for child in node.children() {
            self.part(child, depth + 1)?;
        }
        if self.elements[index].tag == Tag::FeImage
            && let Some(&target) = self.href(node).and_then(|name| self.last.get(name))
        {
            let above = self.elements[target]
                .node
                .parent()
                .map(|node| node.id().get_usize());
            let scope = above.map(|above| self.scope(above)).unwrap_or_default();
            self.open.push(Open {
                target,
                content: target,
                property: FILTER,
                inside: false,
            });
            self.draw(
                self.elements[target].node,
                Scope { inside: 0, ..scope },
                depth + DEFINITION_DEPTH,
            )?;
            self.open.pop();
        }
        Ok(())
    }
}

fn spend(left: &mut u64, cost: u64) -> Result<(), ImageError> {
    *left = left.checked_sub(cost).ok_or_else(|| {
        too_large("its styles, patterns, masks, markers or copies come to too much")
    })?;
    Ok(())
}

fn deep(depth: usize) -> Result<(), ImageError> {
    if depth > DEPTH {
        return Err(too_large("its elements are nested too deeply"));
    }
    Ok(())
}

#[cfg(test)]
mod tests;
