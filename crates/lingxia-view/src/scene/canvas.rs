//! A `<canvas>` drawing: the recorded op stream, decoded and checked once into paths in
//! content-box points. Op codes match the runtime's recorder.
use crate::protocol::limits;
use serde_json::Value;
use std::f64::consts::TAU;
use std::sync::Arc;
use vello_cpu::kurbo::{
    Affine, Arc as ArcSegment, BezPath, Cap, Circle, Join, PathEl, Point, Rect, RoundedRect, Shape,
    Stroke,
};
use vello_cpu::peniko::Fill;

const SAVE: u64 = 0;
const RESTORE: u64 = 1;
const TRANSFORM: u64 = 2;
const SET_TRANSFORM: u64 = 3;
const ALPHA: u64 = 4;
const FILL_STYLE: u64 = 5;
const STROKE_STYLE: u64 = 6;
const LINE_WIDTH: u64 = 7;
const LINE_CAP: u64 = 8;
const LINE_JOIN: u64 = 9;
const LINE_DASH: u64 = 10;
const BEGIN_PATH: u64 = 11;
const MOVE: u64 = 12;
const LINE: u64 = 13;
const QUAD: u64 = 14;
const CUBIC: u64 = 15;
const ARC: u64 = 16;
const RECT: u64 = 17;
const ROUND_RECT: u64 = 18;
const CLOSE: u64 = 19;
const FILL: u64 = 20;
const STROKE: u64 = 21;
const CLIP: u64 = 22;
const FILL_RECT: u64 = 23;
const STROKE_RECT: u64 = 24;
const POINTS: u64 = 25;
const RECTS: u64 = 26;

/// Largest coordinate, transform entry or angle the stream carries.
const COORD: f64 = 1e7;
const SAVE_DEPTH: usize = 64;
const DASHES: usize = 16;
const LINE_WIDTH_MAX: f64 = 1e4;
const RADIUS_MAX: f64 = 1e4;
const TOLERANCE: f64 = 0.1;
/// Largest scale or skew a transform reaches; it keeps flattened curves bounded.
const SCALE_MAX: f64 = 1e4;

/// One paint step. Paths are in the space `transform` maps into content-box points.
pub(crate) enum Item {
    Fill {
        path: BezPath,
        transform: Affine,
        style: Option<usize>,
        alpha: f32,
        rule: Fill,
    },
    Stroke {
        path: BezPath,
        transform: Affine,
        style: Option<usize>,
        alpha: f32,
        stroke: Stroke,
    },
    /// Content-box points, intersected with the clips already open.
    Clip {
        path: BezPath,
        rule: Fill,
    },
    Unclip,
}

/// A decoded drawing. A `None` style is `currentColor`.
pub(crate) struct Drawing {
    pub items: Vec<Item>,
    pub styles: Vec<String>,
    /// Stream values, counted against the frame's `canvasWork`.
    pub work: usize,
    /// Path elements the items paint, for the frame cost estimate.
    pub elements: usize,
}

impl std::fmt::Debug for Drawing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Drawing")
            .field("items", &self.items.len())
            .field("styles", &self.styles)
            .field("work", &self.work)
            .finish()
    }
}

/// A decoded drawing shared by every frame that keeps its record; equal only to itself, so a
/// comparison never walks the paths.
#[derive(Clone, Debug)]
pub(crate) struct Shared(pub Arc<Drawing>);

impl PartialEq for Shared {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

#[derive(Clone)]
struct State {
    ctm: Affine,
    fill: Option<usize>,
    stroke_style: Option<usize>,
    alpha: f32,
    stroke: Stroke,
    clips: usize,
}

struct Reader<'a> {
    ops: &'a [Value],
    at: usize,
}

impl Reader<'_> {
    fn number(&mut self) -> Result<f64, String> {
        let value = self
            .ops
            .get(self.at)
            .ok_or("UI_CANVAS: truncated op")?
            .as_f64()
            .filter(|v| v.is_finite() && v.abs() <= COORD)
            .ok_or("UI_CANVAS: expected a finite number within ±1e7")?;
        self.at += 1;
        Ok(value)
    }

    /// A whole number in `0..=max`.
    fn count(&mut self, max: usize) -> Result<usize, String> {
        let value = self.number()?;
        if value < 0.0 || value.fract() != 0.0 || value > max as f64 {
            return Err(format!("UI_CANVAS: expected a whole number up to {max}"));
        }
        Ok(value as usize)
    }

    fn point(&mut self) -> Result<Point, String> {
        Ok(Point::new(self.number()?, self.number()?))
    }

    fn left(&self) -> usize {
        self.ops.len() - self.at
    }
}

struct Path {
    path: BezPath,
    /// The open subpath's start, for `closePath`.
    start: Option<Point>,
    current: Option<Point>,
}

impl Path {
    fn new() -> Self {
        Self {
            path: BezPath::new(),
            start: None,
            current: None,
        }
    }

    fn move_to(&mut self, p: Point) {
        self.path.move_to(p);
        self.start = Some(p);
        self.current = Some(p);
    }

    /// As on the web, a segment without a current point starts one where it begins.
    fn ensure(&mut self, p: Point) {
        if self.current.is_none() {
            self.move_to(p);
        }
    }

    fn line_to(&mut self, p: Point) {
        if self.current.is_none() {
            self.move_to(p);
        } else {
            self.path.line_to(p);
            self.current = Some(p);
        }
    }

    /// Appends a shape whose elements start with a move.
    fn append(&mut self, shape: &BezPath, then: Point) {
        self.path.extend(shape.elements().iter().copied());
        self.start = Some(then);
        self.current = Some(then);
    }
}

fn rule(reader: &mut Reader<'_>) -> Result<Fill, String> {
    match reader.count(1)? {
        0 => Ok(Fill::NonZero),
        _ => Ok(Fill::EvenOdd),
    }
}

fn affine(reader: &mut Reader<'_>) -> Result<Affine, String> {
    let mut coeffs = [0.0; 6];
    for coeff in &mut coeffs {
        *coeff = reader.number()?;
    }
    Ok(Affine::new(coeffs))
}

/// A transform whose linear part stays within `SCALE_MAX` and whose shift stays within `COORD`.
fn bounded(ctm: Affine) -> Result<Affine, String> {
    let [a, b, c, d, e, f] = ctm.as_coeffs();
    if [a, b, c, d].iter().all(|v| v.abs() <= SCALE_MAX) && [e, f].iter().all(|v| v.abs() <= COORD)
    {
        Ok(ctm)
    } else {
        Err("UI_CANVAS: a transform scales past 1e4 or moves past 1e7".into())
    }
}

fn rect_path(x: f64, y: f64, w: f64, h: f64) -> BezPath {
    let mut path = BezPath::new();
    path.move_to((x, y));
    path.line_to((x + w, y));
    path.line_to((x + w, y + h));
    path.line_to((x, y + h));
    path.close_path();
    path
}

/// The swept angle the web's `arc` draws from `start` to `end`.
fn sweep(start: f64, end: f64, counterclockwise: bool) -> f64 {
    if counterclockwise {
        let delta = start - end;
        if delta >= TAU {
            -TAU
        } else {
            -delta.rem_euclid(TAU)
        }
    } else {
        let delta = end - start;
        if delta >= TAU {
            TAU
        } else {
            delta.rem_euclid(TAU)
        }
    }
}

impl Drawing {
    /// Decodes a `{ops, styles}` stream; every count is bounded before it sizes anything.
    pub(crate) fn parse(value: &Value) -> Result<Self, String> {
        let object = value
            .as_object()
            .filter(|object| object.len() == 2)
            .ok_or("UI_CANVAS: expected a recorded drawing")?;
        let ops = object
            .get("ops")
            .and_then(Value::as_array)
            .ok_or("UI_CANVAS: expected a recorded drawing")?;
        let names = object
            .get("styles")
            .and_then(Value::as_array)
            .ok_or("UI_CANVAS: expected a recorded drawing")?;
        if ops.len() > limits::CANVAS_VALUES {
            return Err("UI_CANVAS: drawing has too many numbers".into());
        }
        let mut styles = Vec::with_capacity(names.len().min(limits::CANVAS_STYLE_BYTES));
        let mut style_bytes = 0;
        for name in names {
            let name = name.as_str().ok_or("UI_CANVAS: a colour is a string")?;
            style_bytes += name.len();
            if style_bytes > limits::CANVAS_STYLE_BYTES {
                return Err("UI_CANVAS: drawing names too many colours".into());
            }
            if name != "currentColor" {
                crate::theme::parse(name)?;
            }
            styles.push(name.to_owned());
        }
        let mut reader = Reader { ops, at: 0 };
        let mut items = Vec::new();
        let mut path = Path::new();
        let mut state = State {
            ctm: Affine::IDENTITY,
            fill: None,
            stroke_style: None,
            alpha: 1.0,
            // The web's defaults, not kurbo's round caps and joins: a call equal to one sends nothing.
            stroke: Stroke::new(1.0).with_caps(Cap::Butt).with_join(Join::Miter),
            clips: 0,
        };
        let mut saved: Vec<State> = Vec::new();
        let (mut commands, mut marks, mut elements) = (0usize, 0usize, 0usize);
        while reader.left() > 0 {
            commands += 1;
            if commands > limits::CANVAS_OPS {
                return Err("UI_CANVAS: drawing has too many commands".into());
            }
            let code = reader.count(RECTS as usize)? as u64;
            let ctm = state.ctm;
            match code {
                SAVE => {
                    if saved.len() >= SAVE_DEPTH {
                        return Err("UI_CANVAS: save nests too deep".into());
                    }
                    saved.push(state.clone());
                    state.clips = 0;
                }
                RESTORE => {
                    let outer = saved.pop().ok_or("UI_CANVAS: unbalanced restore")?;
                    items.extend((0..state.clips).map(|_| Item::Unclip));
                    state = outer;
                }
                TRANSFORM => state.ctm = bounded(ctm * affine(&mut reader)?)?,
                SET_TRANSFORM => state.ctm = bounded(affine(&mut reader)?)?,
                ALPHA => {
                    let alpha = reader.number()?;
                    if !(0.0..=1.0).contains(&alpha) {
                        return Err("UI_CANVAS: globalAlpha is 0..1".into());
                    }
                    state.alpha = alpha as f32;
                }
                FILL_STYLE | STROKE_STYLE => {
                    let index = reader.count(styles.len().saturating_sub(1))?;
                    if index >= styles.len() {
                        return Err("UI_CANVAS: unknown colour".into());
                    }
                    if code == FILL_STYLE {
                        state.fill = Some(index);
                    } else {
                        state.stroke_style = Some(index);
                    }
                }
                LINE_WIDTH => {
                    let width = reader.number()?;
                    if !(width > 0.0 && width <= LINE_WIDTH_MAX) {
                        return Err("UI_CANVAS: lineWidth is above 0, up to 1e4".into());
                    }
                    state.stroke.width = width;
                }
                LINE_CAP => {
                    let cap = [Cap::Butt, Cap::Round, Cap::Square][reader.count(2)?];
                    state.stroke = state.stroke.clone().with_caps(cap);
                }
                LINE_JOIN => {
                    let join = [Join::Miter, Join::Round, Join::Bevel][reader.count(2)?];
                    state.stroke = state.stroke.clone().with_join(join);
                }
                LINE_DASH => {
                    let offset = reader.number()?;
                    let count = reader.count(DASHES)?;
                    let mut dashes = [0.0; DASHES];
                    for dash in dashes.iter_mut().take(count) {
                        *dash = reader.number()?;
                        if *dash < 0.0 {
                            return Err("UI_CANVAS: a dash length is 0 or more".into());
                        }
                    }
                    let dashes = &dashes[..count];
                    let solid = dashes.iter().all(|dash| *dash == 0.0);
                    state.stroke = state
                        .stroke
                        .clone()
                        .with_dashes(offset, if solid { &[][..] } else { dashes });
                }
                BEGIN_PATH => path = Path::new(),
                MOVE => {
                    let p = reader.point()?;
                    path.move_to(ctm * p);
                }
                LINE => {
                    let p = reader.point()?;
                    path.line_to(ctm * p);
                }
                QUAD => {
                    let (c, p) = (ctm * reader.point()?, ctm * reader.point()?);
                    path.ensure(c);
                    path.path.quad_to(c, p);
                    path.current = Some(p);
                }
                CUBIC => {
                    let (c1, c2, p) = (
                        ctm * reader.point()?,
                        ctm * reader.point()?,
                        ctm * reader.point()?,
                    );
                    path.ensure(c1);
                    path.path.curve_to(c1, c2, p);
                    path.current = Some(p);
                }
                ARC => {
                    let center = reader.point()?;
                    let radius = reader.number()?;
                    let (start, end) = (reader.number()?, reader.number()?);
                    let counterclockwise = reader.count(1)? == 1;
                    if radius < 0.0 {
                        return Err("UI_CANVAS: arc takes a radius of 0 or more".into());
                    }
                    let first = Point::new(
                        center.x + radius * start.cos(),
                        center.y + radius * start.sin(),
                    );
                    path.line_to(ctm * first);
                    let swept = sweep(start, end, counterclockwise);
                    if radius > 0.0 && swept != 0.0 {
                        let mut segment = BezPath::new();
                        segment.move_to(first);
                        segment.extend(
                            ArcSegment::new(center, (radius, radius), start, swept, 0.0)
                                .append_iter(TOLERANCE),
                        );
                        segment.apply_affine(ctm);
                        let end = segment.elements().last().and_then(PathEl::end_point);
                        path.path.extend(segment.elements().iter().skip(1).copied());
                        path.current = end.or(path.current);
                    }
                }
                RECT => {
                    let (x, y, w, h) = (
                        reader.number()?,
                        reader.number()?,
                        reader.number()?,
                        reader.number()?,
                    );
                    let mut shape = rect_path(x, y, w, h);
                    shape.apply_affine(ctm);
                    path.append(&shape, ctm * Point::new(x, y));
                }
                ROUND_RECT => {
                    let (x, y, w, h) = (
                        reader.number()?,
                        reader.number()?,
                        reader.number()?,
                        reader.number()?,
                    );
                    let mut radii = [0.0; 4];
                    for radius in &mut radii {
                        *radius = reader.number()?;
                        if !(0.0..=RADIUS_MAX).contains(&*radius) {
                            return Err("UI_CANVAS: a corner radius is 0..1e4".into());
                        }
                    }
                    let rounded = RoundedRect::from_rect(
                        Rect::new(x, y, x + w, y + h),
                        (radii[0], radii[1], radii[2], radii[3]),
                    );
                    let mut shape = BezPath::from_vec(rounded.path_elements(TOLERANCE).collect());
                    shape.apply_affine(ctm);
                    path.append(&shape, ctm * Point::new(x, y));
                }
                CLOSE => {
                    if let Some(start) = path.start {
                        path.path.close_path();
                        path.current = Some(start);
                    }
                }
                FILL | CLIP => {
                    let fill_rule = rule(&mut reader)?;
                    elements += path.path.elements().len();
                    if code == CLIP {
                        state.clips += 1;
                        items.push(Item::Clip {
                            path: path.path.clone(),
                            rule: fill_rule,
                        });
                    } else if !path.path.is_empty() {
                        items.push(Item::Fill {
                            path: path.path.clone(),
                            transform: Affine::IDENTITY,
                            style: state.fill,
                            alpha: state.alpha,
                            rule: fill_rule,
                        });
                    }
                }
                STROKE => {
                    // Strokes widen under the transform current when they are drawn.
                    if !path.path.is_empty() && ctm.determinant().abs() > 1e-12 {
                        elements += path.path.elements().len();
                        let mut user = path.path.clone();
                        user.apply_affine(ctm.inverse());
                        items.push(Item::Stroke {
                            path: user,
                            transform: ctm,
                            style: state.stroke_style,
                            alpha: state.alpha,
                            stroke: state.stroke.clone(),
                        });
                    }
                }
                FILL_RECT | STROKE_RECT => {
                    let (x, y, w, h) = (
                        reader.number()?,
                        reader.number()?,
                        reader.number()?,
                        reader.number()?,
                    );
                    elements += 5;
                    let shape = rect_path(x, y, w, h);
                    items.push(if code == FILL_RECT {
                        Item::Fill {
                            path: shape,
                            transform: ctm,
                            style: state.fill,
                            alpha: state.alpha,
                            rule: Fill::NonZero,
                        }
                    } else {
                        Item::Stroke {
                            path: shape,
                            transform: ctm,
                            style: state.stroke_style,
                            alpha: state.alpha,
                            stroke: state.stroke.clone(),
                        }
                    });
                }
                POINTS | RECTS => {
                    let radius = if code == POINTS {
                        let radius = reader.number()?;
                        if !(radius > 0.0 && radius <= RADIUS_MAX) {
                            return Err("UI_CANVAS: a point radius is above 0, up to 1e4".into());
                        }
                        radius
                    } else {
                        0.0
                    };
                    let stride = if code == POINTS { 2 } else { 4 };
                    let count = reader.count(limits::CANVAS_MARKS)?;
                    marks += count;
                    if marks > limits::CANVAS_MARKS {
                        return Err("UI_CANVAS: drawing has too many marks".into());
                    }
                    if reader.left() < count * stride {
                        return Err("UI_CANVAS: truncated op".into());
                    }
                    // Every mark of the set is one subpath of a single path.
                    let mut shape = BezPath::new();
                    for _ in 0..count {
                        if code == POINTS {
                            let center = reader.point()?;
                            shape.extend(Circle::new(center, radius).path_elements(TOLERANCE));
                        } else {
                            let (x, y, w, h) = (
                                reader.number()?,
                                reader.number()?,
                                reader.number()?,
                                reader.number()?,
                            );
                            shape.extend(rect_path(x, y, w, h).elements().iter().copied());
                        }
                    }
                    elements += shape.elements().len();
                    if !shape.is_empty() {
                        items.push(Item::Fill {
                            path: shape,
                            transform: ctm,
                            style: state.fill,
                            alpha: state.alpha,
                            rule: Fill::NonZero,
                        });
                    }
                }
                _ => return Err(format!("UI_CANVAS: unknown op {code}")),
            }
        }
        if !saved.is_empty() {
            return Err("UI_CANVAS: unbalanced save".into());
        }
        items.extend((0..state.clips).map(|_| Item::Unclip));
        Ok(Self {
            items,
            styles,
            work: ops.len(),
            elements,
        })
    }

    /// The slot of `style` in a colour table resolved from `styles`, `currentColor` last.
    pub(crate) fn slot(&self, style: Option<usize>) -> usize {
        style.unwrap_or(self.styles.len())
    }

    /// The colour an item paints from `colors`, the table `slot` indexes, under `alpha`;
    /// `None` when it would draw nothing.
    pub(crate) fn tint(
        &self,
        colors: &[[u8; 4]],
        style: Option<usize>,
        alpha: f32,
    ) -> Option<[u8; 4]> {
        let [r, g, b, a] = *colors.get(self.slot(style))?;
        let a = (f32::from(a) * alpha.clamp(0.0, 1.0)).round() as u8;
        (a > 0).then_some([r, g, b, a])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn parse(ops: Value) -> Result<Drawing, String> {
        Drawing::parse(&json!({ "ops": ops, "styles": ["accent", "#ff0000"] }))
    }

    #[test]
    fn a_drawing_decodes_into_fills_strokes_and_one_path_per_mark_set() {
        let drawing = parse(json!([
            5, 0, 23, 0, 0, 10, 10, 11, 12, 0, 0, 13, 5, 5, 6, 1, 7, 3, 21, 25, 2, 3, 1, 1, 4, 4,
            9, 9
        ]))
        .unwrap();
        assert_eq!(drawing.items.len(), 3);
        assert!(matches!(
            drawing.items[0],
            Item::Fill { style: Some(0), .. }
        ));
        match &drawing.items[1] {
            Item::Stroke { stroke, style, .. } => {
                assert_eq!(stroke.width, 3.0);
                assert_eq!(*style, Some(1));
            }
            _ => panic!("expected a stroke"),
        }
        match &drawing.items[2] {
            Item::Fill { path, .. } => {
                let moves = path
                    .elements()
                    .iter()
                    .filter(|el| matches!(el, PathEl::MoveTo(_)))
                    .count();
                assert_eq!(moves, 3, "three dots, one path");
            }
            _ => panic!("expected the mark set"),
        }
        assert_eq!(drawing.work, 28);
    }

    #[test]
    fn a_truncated_op_is_refused() {
        assert!(
            parse(json!([23, 0, 0, 10]))
                .unwrap_err()
                .contains("truncated")
        );
        assert!(
            parse(json!([25, 1, 3, 0, 0, 1]))
                .unwrap_err()
                .contains("truncated")
        );
    }

    #[test]
    fn an_unknown_op_is_refused() {
        assert!(parse(json!([27])).unwrap_err().starts_with("UI_CANVAS"));
        assert!(parse(json!([1.5])).unwrap_err().starts_with("UI_CANVAS"));
    }

    #[test]
    fn a_number_that_is_not_finite_or_is_far_off_is_refused() {
        // A NaN crosses the engine as null.
        assert!(parse(json!([12, null, 0])).unwrap_err().contains("finite"));
        assert!(parse(json!([12, 1e300, 0])).unwrap_err().contains("finite"));
        assert!(parse(json!([12, "1", 0])).unwrap_err().contains("finite"));
    }

    #[test]
    fn save_and_restore_must_balance() {
        assert!(
            parse(json!([1]))
                .unwrap_err()
                .contains("unbalanced restore")
        );
        assert!(
            parse(json!([0, 0, 1]))
                .unwrap_err()
                .contains("unbalanced save")
        );
        assert!(parse(json!([0, 1, 0, 1])).is_ok());
        let deep: Vec<Value> = (0..=SAVE_DEPTH).map(|_| json!(0)).collect();
        assert!(parse(Value::Array(deep)).unwrap_err().contains("too deep"));
    }

    #[test]
    fn a_clip_opened_inside_a_save_closes_at_its_restore() {
        let drawing = parse(json!([
            0, 17, 0, 0, 5, 5, 22, 0, 23, 0, 0, 9, 9, 1, 23, 0, 0, 9, 9
        ]))
        .unwrap();
        let kinds: Vec<&str> = drawing
            .items
            .iter()
            .map(|item| match item {
                Item::Clip { .. } => "clip",
                Item::Unclip => "unclip",
                Item::Fill { .. } => "fill",
                Item::Stroke { .. } => "stroke",
            })
            .collect();
        assert_eq!(kinds, ["clip", "fill", "unclip", "fill"]);
    }

    #[test]
    fn counts_past_the_limits_are_refused_before_anything_is_sized() {
        let marks = limits::CANVAS_MARKS + 1;
        assert!(
            parse(json!([25, 1, marks]))
                .unwrap_err()
                .starts_with("UI_CANVAS")
        );
        assert!(
            parse(json!([10, 0, DASHES + 1]))
                .unwrap_err()
                .starts_with("UI_CANVAS")
        );
        assert!(parse(json!([5, 2])).unwrap_err().starts_with("UI_CANVAS"));
        assert!(
            parse(json!([2, 1e5, 0, 0, 1, 0, 0]))
                .unwrap_err()
                .contains("transform")
        );
        let many = vec![json!(11); limits::CANVAS_OPS + 1];
        assert!(
            parse(Value::Array(many))
                .unwrap_err()
                .contains("too many commands")
        );
        let long = vec![json!(0); limits::CANVAS_VALUES + 1];
        assert!(
            parse(Value::Array(long))
                .unwrap_err()
                .contains("too many numbers")
        );
        let colours = vec![json!("#000000"); limits::CANVAS_STYLE_BYTES / 7 + 1];
        assert!(
            Drawing::parse(&json!({ "ops": [], "styles": colours }))
                .unwrap_err()
                .contains("too many colours")
        );
        assert!(
            Drawing::parse(&json!({ "ops": [], "styles": ["nope"] }))
                .unwrap_err()
                .starts_with("UI_COLOR")
        );
    }
}
