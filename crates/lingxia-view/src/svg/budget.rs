//! What drawing an SVG takes, counted before any of it is drawn, as for a rasterizer that gives
//! every layer, pattern tile and filter result a picture of its own, a layer up to 25 times the
//! size of what it is drawn into: no less than [`crate::renderer::svg_raster`] takes, which counts
//! on its own what it keeps. A few hundred bytes can ask for any number of them. An allocation that fails
//! ends the process, and what fits may draw for hours.
use super::outline::{Outline, Place};
use std::borrow::Cow;
use usvg::{
    BlendMode, ClipPath, Group, ImageKind, Mask, Node, Paint, Path, Pattern, Stroke, Tree, filter,
    tiny_skia_path::{self, PathSegment, PathStroker, Point, Rect, Transform},
};

/// The most pixels in memory at one time, 256 MB, and the most work. A unit is about a nanosecond on
/// an Apple M4, where the weights below were measured, and up to four on an Intel laptop.
pub(super) const LIMITS: [u64; 2] = [64 << 20, 3_000_000_000];
/// The longest sides tried for a picture that takes too much at the asked size, each with about
/// half the pixels of the one before.
const SMALLER: [u32; 8] = [2896, 2048, 1448, 1024, 724, 512, 362, SMALLEST];
pub(super) const SMALLEST: u32 = 256;

/// What drawing any element takes, in work.
const ELEMENT: u64 = 192;
/// What a pixel of one picture takes to be laid over another, plainly and in a blend mode.
const LAID: u64 = 4;
const BLENDED: u64 = 10;
/// What a point of a path takes while it is filled, and an edge of it, in pixels of memory: an
/// edge is 84 bytes in a list that doubles, a path is copied to be placed.
const POINT: u64 = 16;
const EDGE: u64 = 64;
/// What an edge takes, for itself, for each quarter row it passes and for each edge it crosses,
/// in work.
const SORTED: u64 = 64;
const PASSED: u64 = 16;
const CROSSED: u64 = 4;
/// What a stop of a gradient takes for each shape filled with it, in pixels of memory, and how
/// many of them are looked through for each pixel in the time of one written.
const STOP: u64 = 48;
const STOPS: u64 = 16;
/// How many pixels are painted for each edge a row passes, as a shape in narrow strips takes its
/// paint in short runs.
const RUN: u64 = 8;
/// What a pixel along a stroke too thin to be filled takes, and how many pixels of its paint.
const THIN: [u64; 2] = [128, 32];
/// What the noise filter makes before its first pixel, in work.
const NOISE: u64 = 64_000;
/// What stroking takes for what [`Outline::stroke`] counts, in work.
const STROKED: u64 = 4;
/// What a dash takes until it is drawn, in pixels of memory and of work.
const DASH: [u64; 2] = [128, 256];
/// How many dashes the rasterizer makes of a path at most.
const DASHES: f32 = 1_000_000.0;

/// The largest size, `asked` at most, at which drawing `tree` stays within both limits, with what
/// is counted at that size; `None` if even a small picture passes one. `at` is for the asked size.
/// Nothing but these three decides.
///
/// Counted too high, not too low: a shape is its bounding box, each edge crosses every other one
/// beside it, a filter's results are as large as the layer they apply to and all live to its end.
pub(super) fn fit(tree: &Tree, at: Transform, asked: (u32, u32)) -> Option<((u32, u32), [u64; 2])> {
    let within = |size| {
        let counted = count(tree, resized(at, asked, size), size, LIMITS).ok()?;
        Some((size, counted))
    };
    let side = asked.0.max(asked.1);
    let smaller = |longest: u32| {
        let part = |length: u32| {
            let part = u64::from(length) * u64::from(longest) + u64::from(side / 2);
            ((part / u64::from(side)) as u32).max(1)
        };
        (part(asked.0), part(asked.1))
    };
    within(asked).or_else(|| {
        let mut sizes = SMALLER.into_iter().filter(|longest| *longest < side);
        // One that takes too much at any size is refused without trying all of them.
        let least = within(smaller(sizes.next_back()?))?;
        sizes
            .find_map(|longest| within(smaller(longest)))
            .or(Some(least))
    })
}

/// `at` for a picture of `asked`, for one of `size`.
pub(super) fn resized(at: Transform, asked: (u32, u32), size: (u32, u32)) -> Transform {
    if size == asked {
        return at;
    }
    at.post_scale(
        size.0 as f32 / asked.0 as f32,
        size.1 as f32 / asked.1 as f32,
    )
}

/// The most pixels at one time and all work, or what was counted when one passed its limit.
pub(super) fn count(
    tree: &Tree,
    at: Transform,
    (width, height): (u32, u32),
    limits: [u64; 2],
) -> Result<[u64; 2], [u64; 2]> {
    let canvas = Canvas::new(width, height);
    let mut cost = Cost {
        limits,
        ..Default::default()
    };
    let within = cost
        .take(canvas.pixels())
        .and_then(|()| cost.children(tree.root(), at, canvas));
    let counted = [cost.most, cost.work];
    within.map_or(Err(counted), |()| Ok(counted))
}

/// A picture something is drawn into.
#[derive(Clone, Copy)]
struct Canvas {
    width: u32,
    height: u32,
    /// Left, top, right and bottom of what a layer over it is fitted into. Handed down as they
    /// are, from the picture's own corner to the layer's.
    bounds: [i64; 4],
}

impl Canvas {
    fn new(width: u32, height: u32) -> Self {
        let [w, h] = [width, height].map(i64::from);
        Self {
            width,
            height,
            bounds: [-2 * w, -2 * h, 3 * w, 3 * h],
        }
    }

    fn pixels(self) -> u64 {
        u64::from(self.width) * u64::from(self.height)
    }

    /// A larger picture is drawn in tiles, and a path anew for each.
    fn tiles(self) -> u64 {
        u64::from(self.width.div_ceil(8191)) * u64::from(self.height.div_ceil(8191))
    }

    /// The pixels `bounds` can reach, with one around them for the edges.
    fn reached(self, bounds: Rect) -> u64 {
        let side = |from: f32, to: f32, most: u32| {
            let within = |edge: f32| (edge as i64).clamp(0, i64::from(most));
            (within(to.ceil() + 1.0) - within(from.floor() - 1.0)) as u64
        };
        side(bounds.left(), bounds.right(), self.width)
            * side(bounds.top(), bounds.bottom(), self.height)
    }
}

#[derive(Default)]
struct Cost {
    kept: u64,
    most: u64,
    work: u64,
    limits: [u64; 2],
    /// How many more edges pass a quarter row than the one above it.
    rows: Vec<i64>,
}

/// `None` once a limit is passed.
type Within = Option<()>;

impl Cost {
    /// A picture of `pixels` made, and blank.
    fn take(&mut self, pixels: u64) -> Within {
        self.kept = self.kept.saturating_add(pixels);
        self.most = self.most.max(self.kept);
        (self.kept <= self.limits[0]).then_some(())?;
        self.spend(pixels)
    }

    fn give(&mut self, pixels: u64) {
        self.kept -= pixels;
    }

    fn spend(&mut self, work: u64) -> Within {
        self.work = self.work.saturating_add(work);
        (self.work <= self.limits[1]).then_some(())
    }

    fn children(&mut self, group: &Group, at: Transform, canvas: Canvas) -> Within {
        for node in group.children() {
            self.spend(ELEMENT)?;
            match node {
                Node::Group(inner) => self.group(inner, at, canvas)?,
                Node::Text(text) => self.group(text.flattened(), at, canvas)?,
                Node::Path(path) => self.path(path, at, canvas)?,
                Node::Image(image) => match image.kind() {
                    ImageKind::SVG(tree) => self.picture(tree, at, canvas)?,
                    _ => {
                        let size = image.size();
                        let pixels = (size.width() as u64).saturating_mul(size.height() as u64);
                        self.take(pixels)?;
                        self.spend(4 * pixels + 16 * canvas.pixels())?;
                        self.give(pixels);
                    }
                },
            }
        }
        Some(())
    }

    fn group(&mut self, group: &Group, at: Transform, canvas: Canvas) -> Within {
        let at = at.pre_concat(group.transform());
        if !group.should_isolate() {
            return self.children(group, at, canvas);
        }
        let Some((layer, at)) = layer(group, at, canvas) else {
            return Some(());
        };
        self.take(layer.pixels())?;
        self.children(group, at, layer)?;
        for filter in group.filters() {
            self.filter(filter, at, layer)?;
        }
        if let Some(clip) = group.clip_path() {
            self.clip(clip, at, layer)?;
        }
        if let Some(mask) = group.mask() {
            self.mask(mask, at, layer)?;
        }
        self.give(layer.pixels());
        let each = match group.blend_mode() {
            BlendMode::Normal => LAID,
            _ => BLENDED,
        };
        self.spend(each * layer.pixels())
    }

    /// An SVG in an `image` draws into a picture as large as the canvas.
    fn picture(&mut self, tree: &Tree, at: Transform, canvas: Canvas) -> Within {
        let own = Canvas::new(canvas.width, canvas.height);
        self.take(own.pixels())?;
        self.children(tree.root(), at, own)?;
        self.give(own.pixels());
        self.spend(LAID * own.pixels())
    }

    fn path(&mut self, path: &Path, at: Transform, canvas: Canvas) -> Within {
        if !path.is_visible() {
            return Some(());
        }
        if let Some(fill) = path.fill() {
            self.shape(path.data(), fill.paint(), at, canvas)?;
        }
        if let Some(stroke) = path.stroke() {
            self.stroke(path.data(), stroke, at, canvas)?;
        }
        Some(())
    }

    /// The outline is made as the rasterizer makes it, once what that can take is within limits.
    /// Up to a pixel wide it makes none, but paints along the path.
    fn stroke(
        &mut self,
        path: &tiny_skia_path::Path,
        stroke: &Stroke,
        at: Transform,
        canvas: Canvas,
    ) -> Within {
        let width = f64::from(stroke.width().get());
        let (work, bytes) = Outline::read(path).stroke(Place::at(at), width);
        let dashes = dashes(path, stroke);
        let pixels = match dashes {
            0 => bytes / 4,
            // The path is measured first, in pieces shorter than the dashes may be.
            _ => bytes + dashes * DASH[0],
        };
        self.take(pixels)?;
        self.give(pixels);
        self.spend((work * STROKED).saturating_add(dashes * DASH[1]))?;
        let scale = PathStroker::compute_resolution_scale(&at);
        let how = stroke.to_tiny_skia();
        let dashed = match &how.dash {
            Some(dash) => path.dash(dash, scale).map(Cow::Owned),
            None => Some(Cow::Borrowed(path)),
        };
        let Some(path) = dashed else {
            return Some(());
        };
        if is_thin(how.width, at) {
            return self.thin(&path, stroke.paint(), at, canvas);
        }
        match path.stroke(&how, scale) {
            Some(outline) => self.shape(&outline, stroke.paint(), at, canvas),
            None => Some(()),
        }
    }

    fn thin(
        &mut self,
        path: &tiny_skia_path::Path,
        paint: &Paint,
        at: Transform,
        canvas: Canvas,
    ) -> Within {
        let [each, kept] = self.paint(paint, at, canvas)?;
        if let Some(path) = path.clone().transform(at) {
            let pixels = POINT * path.points().len() as u64;
            self.take(pixels)?;
            let along = along(&path, canvas).saturating_mul(canvas.tiles());
            self.spend(along.saturating_mul(THIN[0] + THIN[1] * each))?;
            self.give(pixels);
        }
        self.give(kept);
        Some(())
    }

    fn shape(
        &mut self,
        path: &tiny_skia_path::Path,
        paint: &Paint,
        at: Transform,
        canvas: Canvas,
    ) -> Within {
        let [each, kept] = self.paint(paint, at, canvas)?;
        if let Some(path) = path.clone().transform(at) {
            let [edges, passed] = self.edges(&path, canvas)?;
            let pixels = POINT * path.points().len() as u64 + EDGE * edges;
            self.take(pixels)?;
            let reached = canvas.reached(path.bounds());
            let runs = (passed / 4).min(reached);
            self.spend(each.saturating_mul(reached + RUN * runs))?;
            self.give(pixels);
        }
        self.give(kept);
        Some(())
    }

    /// What a pixel of `paint` takes, in work, and the pixels taken for it: its tile, its stops.
    fn paint(&mut self, paint: &Paint, at: Transform, canvas: Canvas) -> Option<[u64; 2]> {
        let stops = match paint {
            Paint::Color(_) => return Some([2, 0]),
            Paint::Pattern(pattern) => return Some([16, self.pattern(pattern, at, canvas)?]),
            Paint::LinearGradient(gradient) => gradient.stops().len() as u64,
            Paint::RadialGradient(gradient) => gradient.stops().len() as u64,
        };
        self.take(STOP * stops)?;
        Some([4 + stops / STOPS, STOP * stops])
    }

    /// How many edges the rasterizer sorts for `path`, at most, and how many quarter rows they pass
    /// together, their work counted: it goes from edge to edge in every quarter row, and moves an
    /// edge past each one it crosses, one by one.
    fn edges(&mut self, path: &tiny_skia_path::Path, canvas: Canvas) -> Option<[u64; 2]> {
        // Rounded as the rasterizer rounds.
        let row = |y: f32| i64::from(((y * 256.0) as i32).saturating_add(32) >> 6);
        let rows = 4 * i64::from(canvas.height);
        let [first, last] = [path.bounds().top(), path.bounds().bottom()];
        let [first, last] = [row(first), row(last)].map(|at| at.clamp(0, rows));
        let looked = (last - first) as u64 + 1;
        // Before they are held: a tile may be one pixel wide and millions tall.
        self.spend((looked * PASSED).saturating_mul(canvas.tiles()))?;
        self.rows.clear();
        self.rows.resize(looked as usize, 0);
        let mut edges = 0;
        let mut edge = |points: &[Point]| {
            let range = |of: fn(&Point) -> f32| {
                let ends = |(low, high): (f32, f32), at: f32| (low.min(at), high.max(at));
                let (low, high) = points.iter().map(of).fold((f32::MAX, f32::MIN), ends);
                let rises = points.windows(2).all(|p| of(&p[0]) <= of(&p[1]));
                let falls = points.windows(2).all(|p| of(&p[0]) >= of(&p[1]));
                // A curve is cut where it turns.
                let parts = if rises || falls { 1 } else { points.len() - 1 };
                (low, high, parts as i64)
            };
            let (top, bottom, turns) = range(|p| p.y);
            let [top, bottom] = [row(top), row(bottom)].map(|at| at.clamp(first, last));
            if top == bottom {
                return;
            }
            self.rows[(top - first) as usize] += turns;
            self.rows[(bottom - first) as usize] -= turns;
            let (left, right, bends) = range(|p| p.x);
            // One past a side of the canvas goes on along it.
            let cut = left < 0.0 || right > canvas.width as f32;
            edges += turns * if cut { 3 * bends } else { bends };
        };
        let (mut start, mut at) = (Point::zero(), Point::zero());
        for segment in path.segments() {
            at = match segment {
                PathSegment::MoveTo(to) => {
                    edge(&[at, start]);
                    start = to;
                    to
                }
                PathSegment::LineTo(a) => {
                    edge(&[at, a]);
                    a
                }
                PathSegment::QuadTo(a, b) => {
                    edge(&[at, a, b]);
                    b
                }
                PathSegment::CubicTo(a, b, c) => {
                    edge(&[at, a, b, c]);
                    c
                }
                PathSegment::Close => {
                    edge(&[at, start]);
                    start
                }
            };
        }
        edge(&[at, start]);
        let (mut beside, mut most, mut passed) = (0, 0, 0);
        for change in &self.rows {
            beside += change;
            most = most.max(beside);
            passed += beside;
        }
        let [edges, most, passed] = [edges, most, passed].map(|count| count as u64);
        let work = edges * SORTED + passed * PASSED + edges.saturating_mul(CROSSED * most);
        self.spend(work.saturating_mul(canvas.tiles()))?;
        Some([edges, passed + looked])
    }

    /// The pixels of the tile drawn for one shape and kept while that is filled: rounded as it
    /// does, at the size it shows at.
    fn pattern(&mut self, pattern: &Pattern, at: Transform, canvas: Canvas) -> Option<u64> {
        let (x, y) = at.pre_concat(pattern.transform()).get_scale();
        let tile = Canvas {
            width: (pattern.rect().width() * x).round() as u32,
            height: (pattern.rect().height() * y).round() as u32,
            ..canvas
        };
        self.take(tile.pixels())?;
        self.children(pattern.root(), Transform::from_scale(x, y), tile)?;
        Some(tile.pixels())
    }

    /// A clip path is a picture as large as its layer, kept while the clip path on it draws.
    fn clip(&mut self, clip: &ClipPath, at: Transform, canvas: Canvas) -> Within {
        let pixels = canvas.pixels();
        self.take(pixels)?;
        // Layers in here get no room, which only a pattern can hold.
        let inner = Canvas {
            bounds: [0, 0, 1, 1],
            ..canvas
        };
        self.clipping(clip.root(), at.pre_concat(clip.transform()), inner)?;
        if let Some(clip) = clip.clip_path() {
            self.clip(clip, at, canvas)?;
        }
        self.apply(pixels)?;
        self.give(pixels);
        Some(())
    }

    /// What of a clip path's content is drawn: fills, and groups with a clip path of their own,
    /// each in a picture as large again.
    fn clipping(&mut self, group: &Group, at: Transform, canvas: Canvas) -> Within {
        for node in group.children() {
            self.spend(ELEMENT)?;
            match node {
                Node::Group(inner) => {
                    let at = at.pre_concat(inner.transform());
                    let Some(clip) = inner.clip_path() else {
                        self.clipping(inner, at, canvas)?;
                        continue;
                    };
                    self.take(canvas.pixels())?;
                    self.clipping(inner, at, canvas)?;
                    self.clip(clip, at, canvas)?;
                    self.give(canvas.pixels());
                    self.spend(LAID * canvas.pixels())?;
                }
                Node::Text(text) => self.clipping(text.flattened(), at, canvas)?,
                Node::Path(path) => {
                    if let Some(fill) = path.fill().filter(|_| path.is_visible()) {
                        self.shape(path.data(), fill.paint(), at, canvas)?;
                    }
                }
                Node::Image(_) => {}
            }
        }
        Some(())
    }

    fn mask(&mut self, mask: &Mask, at: Transform, canvas: Canvas) -> Within {
        let pixels = canvas.pixels();
        self.take(pixels)?;
        // A byte for every pixel: what the mask's own rectangle leaves.
        self.take(pixels.div_ceil(4))?;
        self.children(mask.root(), at, canvas)?;
        self.give(pixels.div_ceil(4));
        if let Some(mask) = mask.mask() {
            self.mask(mask, at, canvas)?;
        }
        self.apply(pixels)?;
        self.give(pixels);
        // Its brightness comes first.
        self.spend(8 * pixels)
    }

    /// A picture of `pixels` made into a mask of a byte each, and that applied to the layer.
    fn apply(&mut self, pixels: u64) -> Within {
        self.take(pixels.div_ceil(4))?;
        self.give(pixels.div_ceil(4));
        self.spend(4 * pixels)
    }

    fn filter(&mut self, filter: &filter::Filter, at: Transform, layer: Canvas) -> Within {
        let pixels = layer.pixels();
        for primitive in filter.primitives() {
            // At most two inputs, copied to be changed, and what is made of them, which stays. A
            // shadow is a third picture, blurred with one more.
            let copies = match primitive.kind() {
                filter::Kind::DropShadow(_) => 4,
                _ => 2,
            };
            self.take((copies + 1) * pixels)?;
            if let filter::Kind::Turbulence(_) = primitive.kind() {
                self.spend(NOISE)?;
            }
            self.spend(pixels.saturating_mul(passes(primitive.kind(), at, layer)))?;
            if let filter::Kind::Image(image) = primitive.kind()
                && let Some(region) = primitive.rect().transform(at)
            {
                let (x, y) = at.get_scale();
                let at = Transform::from_row(x, 0.0, 0.0, y, region.x(), region.y());
                let [w, h] = [layer.width, layer.height].map(i64::from);
                let bounds = [0, 0, w, h];
                self.children(image.root(), at, Canvas { bounds, ..layer })?;
            }
            self.give(copies * pixels);
        }
        self.give(pixels * filter.primitives().len() as u64);
        Some(())
    }
}

/// The layer `group` is drawn into, and where in it; `None` for one it leaves out.
fn layer(group: &Group, at: Transform, canvas: Canvas) -> Option<(Canvas, Transform)> {
    let shown = group.layer_bounding_box().transform(at)?;
    let edge = if group.filters().is_empty() { 2 } else { 0 };
    let [left, top] = [shown.x(), shown.y()].map(|from| (from.floor() as i64) - edge);
    let [width, height] =
        [shown.width(), shown.height()].map(|side| (side.ceil() as i64).max(1) + 2 * edge);
    let bounds = canvas.bounds;
    let [right, bottom] = [
        left.saturating_add(width).min(bounds[2]),
        top.saturating_add(height).min(bounds[3]),
    ];
    let [left, top] = [left.max(bounds[0]), top.max(bounds[1])];
    let layer = Canvas {
        width: u32::try_from(right - left).ok()?,
        height: u32::try_from(bottom - top).ok()?,
        bounds,
    };
    let at = Transform::from_translate(-left as f32, -top as f32).pre_concat(at);
    (layer.pixels() > 0).then_some((layer, at))
}

/// How often a filter primitive goes over its picture, copies and colour changes included.
fn passes(kind: &filter::Kind, at: Transform, layer: Canvas) -> u64 {
    let (x, y) = at.get_scale();
    // Under two pixels the blur is another one, exact and slow.
    let blur = |across: f32, down: f32| {
        if across * x < 2.0 && down * y < 2.0 {
            384
        } else {
            48
        }
    };
    16 + match kind {
        filter::Kind::GaussianBlur(fe) => blur(fe.std_dev_x().get(), fe.std_dev_y().get()),
        filter::Kind::DropShadow(fe) => blur(fe.std_dev_x().get(), fe.std_dev_y().get()),
        filter::Kind::DiffuseLighting(_) | filter::Kind::SpecularLighting(_) => 48,
        filter::Kind::ComponentTransfer(_) | filter::Kind::Tile(_) => 16,
        filter::Kind::Merge(merge) => 16 * merge.inputs().len() as u64,
        filter::Kind::Turbulence(noise) => 64 * u64::from(noise.num_octaves()),
        filter::Kind::ConvolveMatrix(convolve) => 3 * convolve.matrix().data().len() as u64,
        filter::Kind::Morphology(fe) => {
            let side = |radius: f32, most: u32| (2 * radius.ceil() as u64).min(u64::from(most));
            side(fe.radius_x().get() * x, layer.width) * side(fe.radius_y().get() * y, layer.height)
        }
        _ => 0,
    }
}

/// Whether the rasterizer takes a stroke for a line without width: up to a pixel, as it measures.
fn is_thin(width: f32, at: Transform) -> bool {
    [(at.sx, at.ky), (at.kx, at.sy)].into_iter().all(|(x, y)| {
        let (x, y) = ((x * width).abs(), (y * width).abs());
        x.max(y) + x.min(y) * 0.5 <= 1.0
    })
}

/// How many pixels a thin stroke of `path` goes along, at most, with some for each line it is made
/// of, those off the canvas too.
fn along(path: &tiny_skia_path::Path, canvas: Canvas) -> u64 {
    let sides = canvas.width as f32 + canvas.height as f32;
    let mut pixels = 0.0;
    let mut part = |points: &[Point]| {
        let longer = |p: &[Point]| (p[1].x - p[0].x).abs().max((p[1].y - p[0].y).abs());
        let length: f32 = points.windows(2).map(longer).sum();
        // A curve crosses the canvas between any two of its turns, and is drawn as lines.
        let (across, lines) = match points.len() {
            2 => (1.0, 0.0),
            count => (2.0 * count as f32 - 3.0, (32.0 * length).sqrt().min(1024.0)),
        };
        let off = length.min(65536.0) / 4096.0;
        pixels += f64::from(length.min(across * sides) + lines + off + 2.0);
    };
    let (mut start, mut at) = (Point::zero(), Point::zero());
    for segment in path.segments() {
        at = match segment {
            PathSegment::MoveTo(to) => {
                start = to;
                to
            }
            PathSegment::LineTo(a) => {
                part(&[at, a]);
                a
            }
            PathSegment::QuadTo(a, b) => {
                part(&[at, a, b]);
                b
            }
            PathSegment::CubicTo(a, b, c) => {
                part(&[at, a, b, c]);
                c
            }
            PathSegment::Close => {
                part(&[at, start]);
                start
            }
        };
    }
    pixels as u64
}

/// How many dashes a stroke is cut into, at most: the length counted is that of the control points.
fn dashes(path: &tiny_skia_path::Path, stroke: &Stroke) -> u64 {
    let Some(dash) = stroke.dasharray() else {
        return 0;
    };
    let (mut length, mut start, mut last) = (0.0, Point::zero(), Point::zero());
    for segment in path.segments() {
        let mut to = |points: &[Point]| {
            for point in points {
                length += point.distance(last);
                last = *point;
            }
        };
        match segment {
            PathSegment::MoveTo(point) => (start, last) = (point, point),
            PathSegment::LineTo(a) => to(&[a]),
            PathSegment::QuadTo(a, b) => to(&[a, b]),
            PathSegment::CubicTo(a, b, c) => to(&[a, b, c]),
            PathSegment::Close => to(&[start]),
        }
    }
    let cycle: f32 = dash.iter().sum();
    (length * dash.len() as f32 / cycle).min(DASHES) as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_too_tall_to_go_through_row_by_row_is_refused_before_its_rows_are_held() {
        let file = r##"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><pattern id="d" patternUnits="userSpaceOnUse" width="1" height="6e7"><path d="M0 0h1v6e7h-1z"/></pattern><path fill="url(#d)" d="M0 0h8v8h-8z"/></svg>"##;
        let tree = crate::svg::parse(file.as_bytes(), &Default::default()).unwrap();
        let mut cost = Cost {
            limits: LIMITS,
            ..Default::default()
        };
        let within = cost.children(tree.root(), Transform::identity(), Canvas::new(8, 8));
        assert!(within.is_none() && cost.most < LIMITS[0], "{}", cost.most);
        assert!(cost.rows.len() < 1 << 16, "{} rows", cost.rows.len());
    }
}
