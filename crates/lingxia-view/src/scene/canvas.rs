//! A `<canvas>` drawing: the recorded op stream, decoded and checked once into paths in
//! content-box points. Op codes match the runtime's recorder. Drawings travel beside the frame,
//! keyed by canvas id, so a new drawing repaints its canvas without a render or a layout.
use crate::protocol::{Record, field, limits, tag};
use std::collections::{HashMap, HashSet};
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
const ELLIPSE: u64 = 27;
const ARC_TO: u64 = 28;
const MITER_LIMIT: u64 = 29;
const CLEAR_RECT: u64 = 30;
/// The highest op code.
const LAST_OP: u64 = CLEAR_RECT;

/// Largest coordinate, transform entry or angle the stream carries.
const COORD: f64 = 1e7;
const SAVE_DEPTH: usize = 64;
const DASHES: usize = 16;
const LINE_WIDTH_MAX: f64 = 1e4;
const RADIUS_MAX: f64 = 1e4;
const TOLERANCE: f64 = 0.1;
/// Largest scale or skew a transform reaches; it keeps flattened curves bounded.
const SCALE_MAX: f64 = 1e4;
/// Device pixels per point the flattening estimate assumes, past every common screen.
const DEVICE_SCALE: f64 = 4.0;
/// The renderers' flattening tolerance, in device pixels.
const FLATTEN_TOLERANCE: f64 = 0.25;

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
    /// Erases what the canvas holds under `path`, within the open clips.
    Clear {
        path: BezPath,
        transform: Affine,
    },
}

/// The items one `draw` or `append` added, after those of the drawing it extended.
pub(crate) struct Chunk {
    items: Vec<Item>,
    previous: Option<Arc<Chunk>>,
}

impl Drop for Chunk {
    // A long run of appends is a long chain: unlink it a link at a time, not recursively.
    fn drop(&mut self) {
        let mut next = self.previous.take();
        while let Some(chunk) = next {
            next = match Arc::try_unwrap(chunk) {
                Ok(mut chunk) => chunk.previous.take(),
                Err(_) => None,
            };
        }
    }
}

/// What a drawing holds across its appends, which the limits bound.
#[derive(Clone, Copy, Default)]
struct Totals {
    commands: usize,
    values: usize,
    marks: usize,
    style_bytes: usize,
    segments: usize,
}

/// A decoded drawing: its chunks, each decoded once, and one colour table they share, which only
/// grows. An append shares every chunk already there. A `None` style is `currentColor`.
pub(crate) struct Drawing {
    last: Option<Arc<Chunk>>,
    pub styles: Vec<String>,
    /// Path elements the items paint, for the frame cost estimate.
    pub elements: usize,
    totals: Totals,
    clears: bool,
}

impl std::fmt::Debug for Drawing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Drawing")
            .field("items", &self.items().count())
            .field("styles", &self.styles)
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
    ops: &'a [f64],
    at: usize,
}

impl Reader<'_> {
    fn number(&mut self) -> Result<f64, String> {
        let value = *self.ops.get(self.at).ok_or("UI_CANVAS: truncated op")?;
        if !(value.is_finite() && value.abs() <= COORD) {
            return Err("UI_CANVAS: expected a finite number within ±1e7".into());
        }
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

/// How far `transform` stretches a length, at most: its largest singular value.
fn stretch(transform: Affine) -> f64 {
    let [a, b, c, d, _, _] = transform.as_coeffs();
    let sum = a * a + b * b + c * c + d * d;
    let det = a * d - b * c;
    ((sum + (sum * sum - 4.0 * det * det).max(0.0).sqrt()) / 2.0).sqrt()
}

/// Line segments `path` flattens into under `scale`, at most: Wang's bound per curve.
fn flattened(path: &BezPath, scale: f64) -> f64 {
    let device = scale * DEVICE_SCALE / FLATTEN_TOLERANCE;
    let mut last = Point::ZERO;
    let mut total = 0.0;
    for element in path.elements() {
        total += match *element {
            PathEl::MoveTo(p) => {
                last = p;
                0.0
            }
            PathEl::LineTo(p) => {
                last = p;
                1.0
            }
            PathEl::QuadTo(c, p) => {
                let bend = (last.to_vec2() - c.to_vec2() * 2.0 + p.to_vec2()).hypot();
                last = p;
                (0.25 * bend * device).sqrt().ceil().max(1.0)
            }
            PathEl::CurveTo(c1, c2, p) => {
                let first = (last.to_vec2() - c1.to_vec2() * 2.0 + c2.to_vec2()).hypot();
                let second = (c1.to_vec2() - c2.to_vec2() * 2.0 + p.to_vec2()).hypot();
                last = p;
                (0.75 * first.max(second) * device).sqrt().ceil().max(1.0)
            }
            PathEl::ClosePath => 1.0,
        };
    }
    total
}

/// Line segments a stroke of `path` flattens into: both sides, every join and cap, and the
/// dashes, which a short pattern on a long path multiplies.
fn stroked(path: &BezPath, transform: Affine, stroke: &Stroke) -> f64 {
    let scale = stretch(transform);
    let period: f64 = stroke.dash_pattern.iter().sum();
    let dashes = if period > 0.0 {
        path.perimeter(1.0) / period * stroke.dash_pattern.len() as f64
    } else {
        0.0
    };
    let rounded = stroke.join == Join::Round || stroke.start_cap == Cap::Round;
    let per_end = if rounded {
        (stroke.width * scale * DEVICE_SCALE / FLATTEN_TOLERANCE)
            .sqrt()
            .ceil()
            + 1.0
    } else {
        2.0
    };
    2.0 * flattened(path, scale) + (path.elements().len() as f64 + 2.0 * dashes) * per_end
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
/// Adds an elliptical arc, its start joined to the current point by a line, as `ellipse` does.
fn arc(
    path: &mut Path,
    ctm: Affine,
    center: Point,
    radii: (f64, f64),
    rotation: f64,
    start: f64,
    swept: f64,
) {
    let unturned = Point::new(
        center.x + radii.0 * start.cos(),
        center.y + radii.1 * start.sin(),
    );
    let first = Affine::rotate_about(rotation, center) * unturned;
    path.line_to(ctm * first);
    if radii.0 > 0.0 && radii.1 > 0.0 && swept != 0.0 {
        let mut segment = BezPath::new();
        segment.move_to(first);
        segment
            .extend(ArcSegment::new(center, radii, start, swept, rotation).append_iter(TOLERANCE));
        segment.apply_affine(ctm);
        let end = segment.elements().last().and_then(PathEl::end_point);
        path.path.extend(segment.elements().iter().skip(1).copied());
        path.current = end.or(path.current);
    }
}

/// `arcTo`: a line to where a circle of `radius` touches both tangents, then the arc between,
/// worked out in user space as the context does.
fn arc_to(path: &mut Path, ctm: Affine, p1: Point, p2: Point, radius: f64) {
    let Some(current) = path.current else {
        path.move_to(ctm * p1);
        return;
    };
    if ctm.determinant().abs() < 1e-12 {
        return;
    }
    let p0 = ctm.inverse() * current;
    let (in_dir, out_dir) = (p0 - p1, p2 - p1);
    let turn = in_dir.cross(out_dir);
    if p0 == p1 || p1 == p2 || radius == 0.0 || turn.abs() < 1e-9 * in_dir.hypot() * out_dir.hypot()
    {
        path.line_to(ctm * p1);
        return;
    }
    let (in_dir, out_dir) = (in_dir.normalize(), out_dir.normalize());
    let half = in_dir.dot(out_dir).clamp(-1.0, 1.0).acos() / 2.0;
    let reach = radius / half.tan();
    let (from, to) = (p1 + in_dir * reach, p1 + out_dir * reach);
    let center = p1 + (in_dir + out_dir).normalize() * (radius / half.sin());
    let start = (from - center).atan2();
    let swept = ((to - center).atan2() - start + std::f64::consts::PI).rem_euclid(TAU)
        - std::f64::consts::PI;
    arc(path, ctm, center, (radius, radius), 0.0, start, swept);
}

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
    /// Nothing drawn: a canvas no drawing reached yet.
    pub(crate) fn empty() -> Self {
        Self {
            last: None,
            styles: Vec::new(),
            elements: 0,
            totals: Totals::default(),
            clears: false,
        }
    }

    /// Decodes one recorded stream and its colour table into a drawing of its own.
    pub(crate) fn parse(ops: &[f64], names: &[String]) -> Result<Self, String> {
        Self::empty().extend(ops, names, false)
    }

    /// This drawing with one more recorded stream on top; what is already decoded is shared.
    pub(crate) fn append(&self, ops: &[f64], names: &[String]) -> Result<Self, String> {
        self.extend(ops, names, true)
    }

    /// Whether an item erases: the drawing must then paint in a layer of its own.
    pub(crate) fn clears(&self) -> bool {
        self.clears
    }

    /// Every item, oldest first.
    pub(crate) fn items(&self) -> impl Iterator<Item = &Item> {
        let mut chunks = Vec::new();
        let mut at = self.last.as_deref();
        while let Some(chunk) = at {
            chunks.push(chunk);
            at = chunk.previous.as_deref();
        }
        chunks
            .into_iter()
            .rev()
            .flat_map(|chunk| chunk.items.iter())
    }

    /// Every count is bounded, across the appends too, before it sizes anything.
    fn extend(&self, ops: &[f64], names: &[String], appending: bool) -> Result<Self, String> {
        let over = |what: String| {
            if appending {
                format!(
                    "UI_CANVAS: a canvas holds at most {what} across its appends; redraw it with draw"
                )
            } else {
                format!("UI_CANVAS: a drawing holds at most {what}")
            }
        };
        // Counted before a renderer flattens anything, so one shape cannot run away either.
        let charge = |totals: &mut Totals, segments: f64| {
            if segments > limits::CANVAS_SEGMENTS as f64 {
                return Err(format!(
                    "UI_CANVAS: one shape flattens into more than {} segments; draw it smaller, \
                     with fewer dashes or with less scale",
                    limits::CANVAS_SEGMENTS
                ));
            }
            totals.segments += segments as usize;
            if totals.segments > limits::CANVAS_SEGMENTS {
                return Err(over(format!(
                    "{} flattened segments",
                    limits::CANVAS_SEGMENTS
                )));
            }
            Ok(())
        };
        let mut totals = self.totals;
        totals.values += ops.len();
        if totals.values > limits::CANVAS_VALUES {
            return Err(over(format!("{} numbers", limits::CANVAS_VALUES)));
        }
        let mut styles = self.styles.clone();
        let mut known: HashMap<String, usize> = styles
            .iter()
            .cloned()
            .enumerate()
            .map(|(slot, name)| (name, slot))
            .collect();
        // Each stream's own colour indices, in the drawing's one table.
        let mut slots = Vec::with_capacity(names.len().min(limits::CANVAS_STYLE_BYTES));
        for name in names {
            let slot = match known.get(name) {
                Some(slot) => *slot,
                None => {
                    totals.style_bytes += name.len();
                    if totals.style_bytes > limits::CANVAS_STYLE_BYTES {
                        return Err(over(format!(
                            "{} bytes of colours",
                            limits::CANVAS_STYLE_BYTES
                        )));
                    }
                    if name != "currentColor" {
                        crate::theme::parse(name)?;
                    }
                    styles.push(name.clone());
                    known.insert(name.clone(), styles.len() - 1);
                    styles.len() - 1
                }
            };
            slots.push(slot);
        }
        let mut reader = Reader { ops, at: 0 };
        let mut items = Vec::new();
        let mut path = Path::new();
        let mut state = State {
            ctm: Affine::IDENTITY,
            fill: None,
            stroke_style: None,
            alpha: 1.0,
            // The context's default miter limit is 10, not the stroker's 4.
            // The web's defaults, not kurbo's round caps and joins: a call equal to one sends nothing.
            stroke: Stroke::new(1.0)
                .with_caps(Cap::Butt)
                .with_join(Join::Miter)
                .with_miter_limit(10.0),
            clips: 0,
        };
        let mut saved: Vec<State> = Vec::new();
        let mut elements = 0;
        let mut clears = self.clears;
        while reader.left() > 0 {
            totals.commands += 1;
            if totals.commands > limits::CANVAS_OPS {
                return Err(over(format!("{} commands", limits::CANVAS_OPS)));
            }
            let code = reader.count(LAST_OP as usize)? as u64;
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
                    let index = reader.count(slots.len().saturating_sub(1))?;
                    let slot = *slots.get(index).ok_or("UI_CANVAS: unknown colour")?;
                    if code == FILL_STYLE {
                        state.fill = Some(slot);
                    } else {
                        state.stroke_style = Some(slot);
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
                MITER_LIMIT => {
                    let limit = reader.number()?;
                    if limit <= 0.0 {
                        return Err("UI_CANVAS: miterLimit is above 0".into());
                    }
                    state.stroke = state.stroke.clone().with_miter_limit(limit);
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
                ARC | ELLIPSE => {
                    let center = reader.point()?;
                    let radii = if code == ARC {
                        let radius = reader.number()?;
                        (radius, radius)
                    } else {
                        (reader.number()?, reader.number()?)
                    };
                    let rotation = if code == ARC { 0.0 } else { reader.number()? };
                    let (start, end) = (reader.number()?, reader.number()?);
                    let counterclockwise = reader.count(1)? == 1;
                    if radii.0 < 0.0 || radii.1 < 0.0 {
                        return Err("UI_CANVAS: an arc or ellipse takes radii of 0 or more".into());
                    }
                    let swept = sweep(start, end, counterclockwise);
                    arc(&mut path, ctm, center, radii, rotation, start, swept);
                }
                ARC_TO => {
                    let (p1, p2) = (reader.point()?, reader.point()?);
                    let radius = reader.number()?;
                    if radius < 0.0 {
                        return Err("UI_CANVAS: arcTo takes a radius of 0 or more".into());
                    }
                    arc_to(&mut path, ctm, p1, p2, radius);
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
                    charge(&mut totals, flattened(&path.path, 1.0))?;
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
                        charge(&mut totals, stroked(&user, ctm, &state.stroke))?;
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
                    charge(
                        &mut totals,
                        if code == FILL_RECT {
                            5.0
                        } else {
                            stroked(&shape, ctm, &state.stroke)
                        },
                    )?;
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
                CLEAR_RECT => {
                    let (x, y, w, h) = (
                        reader.number()?,
                        reader.number()?,
                        reader.number()?,
                        reader.number()?,
                    );
                    elements += 5;
                    charge(&mut totals, 5.0)?;
                    clears = true;
                    items.push(Item::Clear {
                        path: rect_path(x, y, w, h),
                        transform: ctm,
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
                    totals.marks += count;
                    if totals.marks > limits::CANVAS_MARKS {
                        return Err(over(format!("{} marks", limits::CANVAS_MARKS)));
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
                    charge(&mut totals, flattened(&shape, stretch(ctm)))?;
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
        let last = if items.is_empty() {
            self.last.clone()
        } else {
            Some(Arc::new(Chunk {
                items,
                previous: self.last.clone(),
            }))
        };
        Ok(Self {
            last,
            styles,
            elements: self.elements + elements,
            totals,
            clears,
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

/// A drawing's colour table: its named colours through `resolve`, `currentColor` last.
pub(crate) fn colors(
    drawing: &Drawing,
    current: [u8; 4],
    resolve: impl Fn(&str) -> Result<[u8; 4], String>,
) -> Result<Arc<[[u8; 4]]>, String> {
    let mut table = Vec::with_capacity(drawing.styles.len() + 1);
    for style in &drawing.styles {
        table.push(if style == "currentColor" {
            current
        } else {
            resolve(style)?
        });
    }
    table.push(current);
    Ok(table.into())
}

/// The end of the longest run from `start` of clips, unclips and clears that holds a clear and
/// leaves the clip stack as it found it. One erasing layer paints such a run: a layer per clear
/// costs the GPU a pass each, and a scratched card clears hundreds of times.
pub(crate) fn clear_run(items: &[&Item], start: usize) -> Option<usize> {
    let (mut depth, mut cleared, mut end) = (0usize, false, None);
    for (index, item) in items.iter().enumerate().skip(start) {
        match item {
            Item::Clip { .. } => depth += 1,
            Item::Unclip if depth == 0 => break,
            Item::Unclip => depth -= 1,
            Item::Clear { .. } => cleared = true,
            _ => break,
        }
        if depth == 0 && cleared {
            end = Some(index + 1);
        }
    }
    end
}

/// The canvas a record shows, by the id its element carries.
pub(crate) fn id_of(record: &Record) -> Option<u64> {
    (record.tag == tag::CANVAS)
        .then(|| record.get(field::CANVAS_DRAWING))
        .flatten()
        .and_then(serde_json::Value::as_u64)
}

/// The drawings a page's canvases show, by canvas id. Ids are never reused within an isolate,
/// so a drawing for a canvas that went away cannot reach another.
#[derive(Default)]
pub(crate) struct Store {
    drawings: HashMap<u64, Arc<Drawing>>,
}

impl Store {
    pub(crate) fn get(&self, id: u64) -> Option<&Arc<Drawing>> {
        self.drawings.get(&id)
    }

    pub(crate) fn insert(&mut self, id: u64, drawing: Arc<Drawing>) {
        self.drawings.insert(id, drawing);
    }

    /// Keeps only the drawings of canvases in `records`.
    pub(crate) fn keep_shown(&mut self, records: &[Record]) {
        let shown: HashSet<u64> = records.iter().filter_map(id_of).collect();
        self.drawings.retain(|id, _| shown.contains(id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(ops: &[f64]) -> Result<Drawing, String> {
        Drawing::parse(ops, &["accent".into(), "#ff0000".into()])
    }

    #[test]
    fn a_drawing_decodes_into_fills_strokes_and_one_path_per_mark_set() {
        let drawing = parse(&[
            5., 0., 23., 0., 0., 10., 10., 11., 12., 0., 0., 13., 5., 5., 6., 1., 7., 3., 21., 25.,
            2., 3., 1., 1., 4., 4., 9., 9.,
        ])
        .unwrap();
        let items: Vec<&Item> = drawing.items().collect();
        assert_eq!(items.len(), 3);
        assert!(matches!(items[0], Item::Fill { style: Some(0), .. }));
        match items[1] {
            Item::Stroke { stroke, style, .. } => {
                assert_eq!(stroke.width, 3.0);
                assert_eq!(*style, Some(1));
            }
            _ => panic!("expected a stroke"),
        }
        match items[2] {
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
    }

    #[test]
    fn a_truncated_op_is_refused() {
        assert!(
            parse(&[23., 0., 0., 10.])
                .unwrap_err()
                .contains("truncated")
        );
        assert!(
            parse(&[25., 1., 3., 0., 0., 1.])
                .unwrap_err()
                .contains("truncated")
        );
    }

    #[test]
    fn an_unknown_op_is_refused() {
        assert!(parse(&[99.]).unwrap_err().starts_with("UI_CANVAS"));
        assert!(parse(&[1.5]).unwrap_err().starts_with("UI_CANVAS"));
    }

    #[test]
    fn a_number_that_is_not_finite_or_is_far_off_is_refused() {
        assert!(parse(&[12., f64::NAN, 0.]).unwrap_err().contains("finite"));
        assert!(
            parse(&[12., f64::INFINITY, 0.])
                .unwrap_err()
                .contains("finite")
        );
        assert!(parse(&[12., 1e300, 0.]).unwrap_err().contains("finite"));
    }

    #[test]
    fn save_and_restore_must_balance() {
        assert!(parse(&[1.]).unwrap_err().contains("unbalanced restore"));
        assert!(
            parse(&[0., 0., 1.])
                .unwrap_err()
                .contains("unbalanced save")
        );
        assert!(parse(&[0., 1., 0., 1.]).is_ok());
        let deep = vec![0.; SAVE_DEPTH + 1];
        assert!(parse(&deep).unwrap_err().contains("too deep"));
    }

    #[test]
    fn a_clip_opened_inside_a_save_closes_at_its_restore() {
        let drawing = parse(&[
            0., 17., 0., 0., 5., 5., 22., 0., 23., 0., 0., 9., 9., 1., 23., 0., 0., 9., 9.,
        ])
        .unwrap();
        let kinds: Vec<&str> = drawing
            .items()
            .map(|item| match item {
                Item::Clip { .. } => "clip",
                Item::Unclip => "unclip",
                Item::Fill { .. } => "fill",
                Item::Stroke { .. } => "stroke",
                Item::Clear { .. } => "clear",
            })
            .collect();
        assert_eq!(kinds, ["clip", "fill", "unclip", "fill"]);
    }

    #[test]
    fn a_clear_marks_the_drawing_and_every_append_after_it() {
        let plain = parse(&[23., 0., 0., 4., 4.]).unwrap();
        assert!(!plain.clears());
        let cleared = plain.append(&[30., 1., 1., 2., 2.], &[]).unwrap();
        assert!(cleared.clears());
        assert!(
            cleared
                .append(&[23., 0., 0., 1., 1.], &[])
                .unwrap()
                .clears()
        );
        assert!(matches!(cleared.items().last(), Some(Item::Clear { .. })));
        assert!(parse(&[30., 1., 1., 2.]).is_err(), "truncated");
    }

    #[test]
    fn clipped_clears_in_a_row_erase_as_one_run_and_an_open_clip_is_left_outside() {
        let clipped_clear = [0., 17., 0., 0., 5., 5., 22., 0., 30., 0., 0., 5., 5., 1.];
        let mut ops = [clipped_clear, clipped_clear].concat();
        ops.extend([23., 0., 0., 9., 9., 30., 0., 0., 1., 1.]);
        let drawing = parse(&ops).unwrap();
        let items: Vec<&Item> = drawing.items().collect();
        assert_eq!(clear_run(&items, 0), Some(6), "both clipped clears");
        assert_eq!(clear_run(&items, 6), None, "a fill");
        assert_eq!(clear_run(&items, 7), Some(8), "a lone clear");
        // The clip stays open past the fill: only the clear inside it forms a run.
        let open = parse(&[
            17., 0., 0., 5., 5., 22., 0., 30., 0., 0., 5., 5., 23., 0., 0., 9., 9.,
        ])
        .unwrap();
        let items: Vec<&Item> = open.items().collect();
        assert_eq!(clear_run(&items, 0), None);
        assert_eq!(clear_run(&items, 1), Some(2));
    }

    #[test]
    fn counts_past_the_limits_are_refused_before_anything_is_sized() {
        let marks = (limits::CANVAS_MARKS + 1) as f64;
        assert!(
            parse(&[25., 1., marks])
                .unwrap_err()
                .starts_with("UI_CANVAS")
        );
        assert!(
            parse(&[10., 0., (DASHES + 1) as f64])
                .unwrap_err()
                .starts_with("UI_CANVAS")
        );
        assert!(parse(&[5., 2.]).unwrap_err().starts_with("UI_CANVAS"));
        assert!(
            parse(&[2., 1e5, 0., 0., 1., 0., 0.])
                .unwrap_err()
                .contains("transform")
        );
        let many = vec![11.; limits::CANVAS_OPS + 1];
        assert!(parse(&many).unwrap_err().contains("65536 commands"));
        let long = vec![0.; limits::CANVAS_VALUES + 1];
        assert!(parse(&long).unwrap_err().contains("numbers"));
        let colours: Vec<String> = (0..limits::CANVAS_STYLE_BYTES / 7 + 1)
            .map(|index| format!("#{index:06x}"))
            .collect();
        assert!(
            Drawing::parse(&[], &colours)
                .unwrap_err()
                .contains("bytes of colours")
        );
        assert!(
            Drawing::parse(&[], &["nope".into()])
                .unwrap_err()
                .starts_with("UI_COLOR")
        );
    }

    #[test]
    fn an_append_shares_what_is_drawn_maps_its_colours_into_one_table_and_counts_the_whole() {
        let first = Drawing::parse(&[5., 0., 23., 0., 0., 1., 1.], &["accent".into()]).unwrap();
        // The appended stream names its colours from 0 again, and starts from the default state.
        let second = first
            .append(
                &[23., 0., 0., 2., 2., 5., 0., 23., 0., 0., 3., 3.],
                &["#ff0000".into()],
            )
            .unwrap();
        assert!(Arc::ptr_eq(
            second.last.as_ref().unwrap().previous.as_ref().unwrap(),
            first.last.as_ref().unwrap()
        ));
        assert_eq!(second.styles, ["accent", "#ff0000"]);
        let styles: Vec<Option<usize>> = second
            .items()
            .map(|item| match item {
                Item::Fill { style, .. } => *style,
                _ => panic!("expected fills"),
            })
            .collect();
        assert_eq!(styles, [Some(0), None, Some(1)]);
        let mut ops = vec![25., 1., limits::CANVAS_MARKS as f64];
        ops.extend(std::iter::repeat_n(1., limits::CANVAS_MARKS * 2));
        let full = Drawing::parse(&ops, &[]).unwrap();
        let error = full.append(&[25., 1., 1., 0., 0.], &[]).unwrap_err();
        assert!(
            error.contains("across its appends; redraw it with draw"),
            "{error}"
        );
        assert_eq!(
            full.append(&[], &[]).unwrap().items().count(),
            full.items().count()
        );
    }

    #[test]
    fn a_long_run_of_appends_drops_without_recursing() {
        let mut drawing = Drawing::empty();
        for _ in 0..50_000 {
            drawing = drawing.append(&[23., 0., 0., 1., 1.], &[]).unwrap();
        }
        assert_eq!(drawing.items().count(), 50_000);
        drop(drawing);
    }

    #[test]
    fn a_shape_that_would_flatten_into_too_many_segments_is_refused_before_painting() {
        // A dashed stroke a hundred thousand points long, dashed every hundredth of a point.
        let dashed = parse(&[10., 0., 2., 0.01, 0.01, 11., 12., 0., 0., 13., 1e5, 0., 21.]);
        assert!(dashed.unwrap_err().contains("one shape flattens"));
        // A wide round-joined polyline scaled up ten thousand times: every join is a large arc.
        let mut wide = vec![
            2., 1e4, 0., 0., 1e4, 0., 0., 7., 1e4, 9., 1., 11., 12., 0., 0.,
        ];
        for at in 0..200 {
            wide.extend([13., f64::from(at), f64::from(at % 2)]);
        }
        wide.push(21.);
        assert!(parse(&wide).unwrap_err().contains("one shape flattens"));
        // Each shape fits, the whole does not: the limit counts across the drawing.
        let mut many = Vec::new();
        for _ in 0..10_000 {
            many.extend([11., 16., 0., 0., 1e4, 0., 6.28, 0., 20., 0.]);
        }
        let error = parse(&many).unwrap_err();
        assert!(error.contains("flattened segments"), "{error}");
        // An ordinary scatter of the most marks fits.
        let mut dots = vec![25., 3., limits::CANVAS_MARKS as f64];
        dots.extend(std::iter::repeat_n(50., limits::CANVAS_MARKS * 2));
        assert!(parse(&dots).is_ok());
    }

    fn only_path(drawing: &Drawing) -> &BezPath {
        match drawing.items().next() {
            Some(Item::Fill { path, .. }) | Some(Item::Stroke { path, .. }) => path,
            _ => panic!("expected one painted path"),
        }
    }

    #[test]
    fn arc_to_rounds_the_corner_between_its_tangents() {
        // From (0, 0) toward the corner (10, 0), then down to (10, 10), with a radius of 5.
        let drawing = parse(&[11., 12., 0., 0., 28., 10., 0., 10., 10., 5., 21.]).unwrap();
        let path = only_path(&drawing);
        let points: Vec<Point> = path
            .elements()
            .iter()
            .filter_map(PathEl::end_point)
            .collect();
        let near = |a: Point, b: Point| (a - b).hypot() < 1e-6;
        assert!(
            near(points[1], Point::new(5., 0.)),
            "a line to the first tangent"
        );
        assert!(
            near(*points.last().unwrap(), Point::new(10., 5.)),
            "ends on the second"
        );
        // Collinear points, or a radius of 0, draw a line to the corner.
        let straight = parse(&[11., 12., 0., 0., 28., 5., 0., 10., 0., 5., 21.]).unwrap();
        assert_eq!(only_path(&straight).elements().len(), 2);
        assert!(parse(&[11., 12., 0., 0., 28., 5., 0., 10., 0., -1., 21.]).is_err());
    }

    #[test]
    fn an_ellipse_starts_on_its_rotated_rim_and_a_bad_one_is_refused() {
        let quarter = std::f64::consts::FRAC_PI_2;
        let drawing =
            parse(&[11., 27., 50., 50., 20., 10., quarter, 0., quarter, 0., 21.]).unwrap();
        let start = only_path(&drawing).elements()[0].end_point().unwrap();
        assert!((start - Point::new(50., 70.)).hypot() < 1e-6, "{start:?}");
        assert!(parse(&[11., 27., 0., 0., -1., 1., 0., 0., 1., 0.]).is_err());
        assert!(
            parse(&[11., 27., 0., 0., 1., 1., 0., 0.]).is_err(),
            "truncated"
        );
    }

    #[test]
    fn a_stroke_starts_with_butt_caps_a_miter_join_at_ten_and_a_bad_limit_is_refused() {
        let stroke_of = |drawing: Drawing| {
            let limit = match drawing.items().next() {
                Some(Item::Stroke { stroke, .. }) => {
                    assert_eq!(stroke.start_cap, Cap::Butt);
                    assert_eq!(stroke.end_cap, Cap::Butt);
                    assert_eq!(stroke.join, Join::Miter);
                    stroke.miter_limit
                }
                _ => panic!("expected a stroke"),
            };
            limit
        };
        assert_eq!(stroke_of(parse(&[24., 0., 0., 1., 1.]).unwrap()), 10.0);
        assert_eq!(
            stroke_of(parse(&[29., 3., 24., 0., 0., 1., 1.]).unwrap()),
            3.0
        );
        assert!(parse(&[29., 0.]).is_err());
    }

    #[test]
    fn the_store_keeps_only_the_drawings_of_canvases_still_shown() {
        let canvas = |id: u64| Record {
            tag: tag::CANVAS,
            parent: None,
            key: String::new(),
            test_id: String::new(),
            text: String::new(),
            fields: vec![(field::CANVAS_DRAWING, serde_json::json!(id))].into(),
            refused: Vec::new(),
        };
        let mut store = Store::default();
        store.insert(1, Arc::new(Drawing::empty()));
        store.insert(2, Arc::new(Drawing::empty()));
        store.keep_shown(&[canvas(2)]);
        assert!(store.get(1).is_none());
        assert!(store.get(2).is_some());
    }
}
