//! `<canvas>` drawings: taken from the isolate beside its frames and kept by canvas id, so a
//! drawing made outside render repaints its canvas without a render or a layout.
use super::*;
use crate::animation::Wakeup;
use crate::engine::{JSArray, JSContext, JSTypedArray, JSValue};
use crate::protocol::{Record, limits};
use crate::scene::canvas::Drawing;
use std::collections::HashSet;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

/// One drawing the isolate queued for a canvas.
struct Queued {
    id: u64,
    /// On top of what the canvas shows, rather than in its place.
    append: bool,
    ops: Vec<f64>,
    styles: Vec<String>,
    texts: Vec<String>,
}

/// Ids of the canvases the committed render animates, as the isolate last said.
pub(super) type Animating = Arc<Mutex<Vec<u64>>>;

/// `measureText`'s native half: the page's fonts and each canvas's font base, shaped through the
/// path `fillText` draws by.
pub(super) struct Measurer {
    fonts: parley::FontContext,
    contexts: parley::LayoutContext<crate::text::RunBrush>,
    pub(super) locale: Option<parley::fontique::Language>,
    pub(super) faces: HashMap<String, Vec<String>>,
    pub(super) scale: crate::text::scale::TextScale,
    /// Each canvas's own font size and text-scale cap, as its last drawing was decoded.
    bases: HashMap<u64, (Option<f32>, Option<f32>)>,
    /// Canvases measured before their base was known, in an `em`, `%` or `rem` size.
    guessed: HashSet<u64>,
    cache: HashMap<(String, String), String>,
}

pub(super) type Measure = Arc<Mutex<Measurer>>;

/// A cache this large is dropped whole: a page measuring ever new strings stays bounded.
const MEASURED: usize = 4096;

impl Measurer {
    pub(super) fn new(renderer: &crate::layout::Renderer) -> Self {
        Self {
            fonts: renderer.fonts.clone(),
            contexts: parley::LayoutContext::new(),
            locale: renderer.locale,
            faces: renderer.font_faces.clone(),
            scale: renderer.text_scale.clone(),
            bases: HashMap::new(),
            guessed: HashSet::new(),
            cache: HashMap::new(),
        }
    }

    /// The page's fonts changed: measure again with them.
    pub(super) fn refonted(&mut self, renderer: &crate::layout::Renderer) {
        self.fonts = renderer.fonts.clone();
        self.faces = renderer.font_faces.clone();
        self.locale = renderer.locale;
        self.cache.clear();
    }

    fn base(&mut self, id: u64, relative: bool) -> crate::scene::canvas::FontBase {
        let (size, cap) = match self.bases.get(&id) {
            Some(known) => *known,
            None => {
                if relative {
                    self.guessed.insert(id);
                }
                (None, None)
            }
        };
        crate::scene::canvas::FontBase {
            em: self.scale.map_capped(size.unwrap_or(14.0), cap),
            rem: self.scale.map_capped(16.0, cap),
        }
    }

    /// Records the base a canvas's drawing decoded with; true when a measurement made since
    /// used another, so its `paint` must run again.
    fn learn(&mut self, id: u64, base: (Option<f32>, Option<f32>)) -> bool {
        let before = self.bases.insert(id, base);
        let guessed = self.guessed.remove(&id);
        before.map_or(guessed && base != (None, None), |before| before != base)
    }

    /// `spec` is `canvas|size|unit|weight|style|angle|` then the seven text-style values, `rtl`,
    /// and the family lines last. The answer: `[width, inkLeft, inkRight, inkAbove, inkBelow,
    /// ascent, descent, size]`, the ink from the line's left end and the baseline.
    fn measure(&mut self, spec: &str, text: &str) -> Result<String, String> {
        let bad = || format!("UI_CANVAS: malformed measureText font {spec:?}");
        let mut parts = spec.splitn(15, '|');
        let mut numbers = [0.0f64; 14];
        for slot in &mut numbers {
            *slot = parts
                .next()
                .and_then(|part| part.parse().ok())
                .filter(|n: &f64| n.is_finite())
                .ok_or_else(bad)?;
        }
        let family = parts.next().ok_or_else(bad)?;
        let [
            id,
            size,
            unit,
            weight,
            slant,
            angle,
            ls,
            ls_unit,
            ws,
            ws_unit,
            kerning,
            width,
            caps,
            rtl,
        ] = numbers;
        let relative =
            unit != 0.0 || (ls != 0.0 && ls_unit != 0.0) || (ws != 0.0 && ws_unit != 0.0);
        let base = self.base(id as u64, relative);
        let size = (match unit as u8 {
            0 => size as f32,
            1 => size as f32 * base.em,
            2 => size as f32 * base.rem,
            _ => size as f32 / 100.0 * base.em,
        })
        .clamp(0.0, 1e4);
        let mut names: Vec<&str> = family.split('\n').collect();
        let generic = names.pop().unwrap_or("sans");
        let font = crate::scene::canvas::Font {
            size,
            weight: weight.clamp(1.0, 1000.0) as f32,
            slant: match slant as u8 {
                0 => crate::scene::canvas::Slant::Normal,
                1 => crate::scene::canvas::Slant::Italic,
                _ => crate::scene::canvas::Slant::Oblique(angle.clamp(-90.0, 90.0) as f32),
            },
            families: names.into_iter().take(4).map(Arc::from).collect(),
            generic: crate::text::style::Family::parse(generic),
            ..Default::default()
        };
        let font = crate::scene::canvas::TextStyle {
            letter_spacing: (ls as f32, ls_unit as u8),
            word_spacing: (ws as f32, ws_unit as u8),
            kerning: kerning != 2.0,
            width: (width as f32 / 100.0).clamp(0.5, 2.0),
            caps: caps as u8,
        }
        .apply(&font, base);
        let key = (format!("{font:?}|{rtl}"), text.to_owned());
        if let Some(hit) = self.cache.get(&key) {
            return Ok(hit.clone());
        }
        let shaped = if size > 0.0 {
            crate::text::shape::shape_canvas(
                &mut self.fonts,
                &mut self.contexts,
                self.locale,
                &self.faces,
                text,
                &font,
                rtl == 1.0,
            )
        } else {
            crate::scene::canvas::Shaped {
                outline: Default::default(),
                width: 0.0,
                ascent: 0.0,
                descent: 0.0,
            }
        };
        use vello_cpu::kurbo::Shape;
        let ink = if shaped.outline.is_empty() {
            Default::default()
        } else {
            shaped.outline.bounding_box()
        };
        let answer = serde_json::to_string(&[
            shaped.width,
            ink.x0,
            ink.x1,
            -ink.y0,
            ink.y1,
            shaped.ascent,
            shaped.descent,
            f64::from(size),
        ])
        .map_err(|e| e.to_string())?;
        if self.cache.len() >= MEASURED {
            self.cache.clear();
        }
        self.cache.insert(key, answer.clone());
        Ok(answer)
    }
}

/// Lets the isolate say a drawing waits, so frames take drawings only when there are some, and
/// which canvases animate, so frames come only while one of them shows.
pub(super) fn install(
    context: &JSContext,
    due: &Arc<AtomicBool>,
    animating: &Animating,
    measurer: &Measure,
) -> Result<(), String> {
    let measurer = Arc::clone(measurer);
    // Synchronous, so `measureText` answers in place; shaping stays native.
    let measure = crate::engine::JSFunc::new(context, move |spec: String, text: String| {
        let mut measurer = measurer.lock().unwrap_or_else(|e| e.into_inner());
        measurer.measure(&spec, &text).unwrap_or_else(|error| {
            log::error!(target: "lingxia_view", "{error}");
            "null".into()
        })
    })
    .map_err(|e| e.to_string())?;
    let due = Arc::clone(due);
    let queued = crate::engine::JSFunc::new(context, move || due.store(true, Ordering::Release))
        .map_err(|e| e.to_string())?;
    let animating = Arc::clone(animating);
    let animated = crate::engine::JSFunc::new(context, move |ids: String| {
        let ids = ids.split(',').filter_map(|id| id.parse().ok()).collect();
        *animating.lock().unwrap_or_else(|e| e.into_inner()) = ids;
    })
    .map_err(|e| e.to_string())?;
    let failed = crate::engine::JSFunc::new(context, |message: String| {
        log::error!(target: "lingxia_view", "{message}");
    })
    .map_err(|e| e.to_string())?;
    let global = context.global();
    global
        .set("__lingxiaCanvasQueued", queued)
        .map_err(|e| e.to_string())?;
    global
        .set("__lingxiaCanvasAnimating", animated)
        .map_err(|e| e.to_string())?;
    global
        .set("__lingxiaCanvasMeasure", measure)
        .map_err(|e| e.to_string())?;
    global
        .set("__lingxiaCanvasFailed", failed)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// The canvases a frame shows on screen, by id.
pub(super) fn shown(records: &[Record], display: &crate::DisplayList) -> Vec<u64> {
    records
        .iter()
        .zip(&display.nodes)
        .filter_map(|(record, node)| {
            let id = crate::scene::canvas::id_of(record)?;
            (node.visible_bounds[2] > 0.0 && node.visible_bounds[3] > 0.0).then_some(id)
        })
        .collect()
}

#[derive(Clone, Copy)]
enum Kind {
    Overrun,
    Failed,
}

/// The native half of `onFrame`.
#[derive(Default)]
pub(super) struct Frames {
    /// The canvases the last prepared frame showed on screen.
    pub(super) shown: Vec<u64>,
    /// The animated canvases the last frame ran, and when one is next due in its time.
    asked: Vec<u64>,
    due: Option<f64>,
    /// A still test page: after a canvas's first frame, frames run only when stepped.
    still: bool,
    still_ms: Option<f64>,
    step: Option<f64>,
    stepped: bool,
    overruns: u32,
    said: [Option<std::time::Instant>; 2],
}

impl Frames {
    /// Whether a report of `kind` may go out: at most one a second.
    fn warned(&mut self, kind: Kind) -> bool {
        let said = &mut self.said[kind as usize];
        if said.is_some_and(|at| at.elapsed() < Duration::from_secs(1)) {
            return false;
        }
        *said = Some(std::time::Instant::now());
        true
    }
}

impl ViewSession {
    /// Animated canvases the last prepared frame showed on screen.
    fn animated_shown(&self) -> Vec<u64> {
        let animating = self
            .canvas_animating
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        self.canvas_frames
            .shown
            .iter()
            .copied()
            .filter(|id| animating.contains(id))
            .collect()
    }

    fn frames_run(&self) -> bool {
        self.animations.visible() && !self.animations.covered()
    }

    /// When an animated canvas wants a frame: it shows on a visible, uncovered page and its
    /// `onFrame` is due. One that came on screen since the last frame asks for the next.
    pub(super) fn canvas_wakeup(&self, now: Duration) -> Result<Wakeup, String> {
        let shown = self.animated_shown();
        if !self.frames_run() || shown.is_empty() {
            return Ok(Wakeup::None);
        }
        if shown != self.canvas_frames.asked {
            return Ok(Wakeup::NextFrame);
        }
        // A still page's frames run only when stepped, and a step schedules its own frame.
        if self.canvas_frames.still {
            return Ok(Wakeup::None);
        }
        let Some(due) = self.canvas_frames.due else {
            return Ok(Wakeup::None);
        };
        let at = self.animations.sample_time(now, now)?.as_secs_f64() * 1000.0;
        Ok(if due <= at + 1.0 {
            Wakeup::NextFrame
        } else {
            Wakeup::After(Duration::from_secs_f64((due - at) / 1000.0))
        })
    }

    /// A still test page runs a canvas's first frame, then one frame per step.
    pub fn set_canvas_still(&mut self, still: bool) {
        self.canvas_frames.still = still;
        if !still {
            self.canvas_frames.step = None;
            self.canvas_frames.still_ms = None;
        }
    }

    /// The next frame runs `onFrame` once, `delta_ms` on.
    pub fn step_canvas_frames(&mut self, delta_ms: f64) {
        self.canvas_frames.step = Some(delta_ms);
    }

    /// Whether the last prepared frame took a step.
    pub fn take_canvas_stepped(&mut self) -> bool {
        std::mem::take(&mut self.canvas_frames.stepped)
    }

    /// Frame-budget overruns of `onFrame` since the last call.
    pub fn take_canvas_overruns(&mut self) -> u32 {
        std::mem::take(&mut self.canvas_frames.overruns)
    }

    /// Before a frame takes the canvas queue: runs `onFrame` of each animated canvas it shows,
    /// at `time`, the frame's timeline time, and learns when one is next due.
    pub(super) fn canvas_frame(&mut self, time: Duration) -> Result<(), String> {
        let ids = if self.frames_run() {
            self.animated_shown()
        } else {
            Vec::new()
        };
        let frames = &mut self.canvas_frames;
        let step = if frames.still {
            frames.step.take()
        } else {
            None
        };
        frames.stepped = step.is_some();
        if ids.is_empty() {
            frames.asked = ids;
            frames.due = None;
            return Ok(());
        }
        let ms = time.as_secs_f64() * 1000.0;
        let (ms, first_only) = if frames.still {
            let at = frames.still_ms.unwrap_or(ms) + step.unwrap_or(0.0);
            frames.still_ms = Some(at);
            (at, step.is_none())
        } else {
            (ms, false)
        };
        let list = ids.iter().map(u64::to_string).collect::<Vec<_>>().join(",");
        let source = format!(
            "typeof __lingxiaCanvasFrame === 'function' ? __lingxiaCanvasFrame({ms}, [{list}], {first_only}) : -1"
        );
        let started = std::time::Instant::now();
        let due = self.execute(|| {
            self.context
                .eval::<f64>(Source::from_bytes(source.as_bytes()))
                .map_err(|e| crate::engine::js_error(&self.context, e))
        });
        let spent = started.elapsed();
        let frames = &mut self.canvas_frames;
        frames.asked = ids;
        frames.due = match due {
            Ok(due) => (due >= 0.0).then_some(due),
            // An interrupted page is discarded as for a render.
            Err(error) if error.starts_with("UI_TIMEOUT:") => return Err(error),
            Err(error) => {
                if frames.warned(Kind::Failed) {
                    log::error!(target: "lingxia_view", "UI_CANVAS: a canvas frame failed: {error}");
                }
                Some(0.0)
            }
        };
        if spent > super::frame_budget() {
            frames.overruns += 1;
            // A slow `onFrame` overruns every frame: say so once a second.
            if frames.warned(Kind::Overrun) && self.overrun.borrow().is_none() {
                *self.overrun.borrow_mut() = Some(format!(
                    "{} onFrame overran its budget ({} ms)",
                    super::OVERRUN,
                    spent.as_millis()
                ));
            }
        }
        Ok(())
    }

    /// Whether the isolate queued a drawing that no frame took yet.
    pub fn canvas_due(&self) -> bool {
        self.canvas_due.load(Ordering::Acquire)
    }

    /// Takes the queued drawings for the canvases `records` show and repaints them in the
    /// retained layout. A drawing for a canvas not shown, or past a limit, is dropped and said.
    pub(super) fn take_canvas(&mut self, records: &[Record]) -> Result<(), String> {
        if !self.canvas_due.swap(false, Ordering::AcqRel) {
            return Ok(());
        }
        let taken = match self.execute(|| read_queue(&self.context)) {
            Ok(taken) => taken,
            // Only the runtime fills the queue; a malformed one costs the drawings, not the page.
            Err(error) => {
                log::error!(target: "lingxia_view", "{error}; the queued drawings were dropped");
                return Ok(());
            }
        };
        let shown: HashMap<u64, usize> = records
            .iter()
            .enumerate()
            .filter_map(|(at, record)| crate::scene::canvas::id_of(record).map(|id| (id, at)))
            .collect();
        let mut changed = HashSet::new();
        let mut remeasure = Vec::new();
        let mut work = 0;
        for Queued {
            id,
            append,
            ops,
            styles,
            texts,
        } in taken
        {
            let Some(&at) = shown.get(&id) else {
                log::error!(
                    target: "lingxia_view",
                    "UI_CANVAS: a drawing for a canvas no longer shown was dropped"
                );
                continue;
            };
            let record = &records[at];
            let (size, cap) = base_of(records, at);
            let base = crate::scene::canvas::FontBase {
                em: self
                    .renderer
                    .text_scale
                    .map_capped(size.unwrap_or(14.0), cap),
                rem: self.renderer.text_scale.map_capped(16.0, cap),
            };
            if self
                .canvas_measure
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .learn(id, (size, cap))
            {
                remeasure.push(id);
            }
            work += ops.len();
            let drawing = if work > limits::CANVAS_WORK {
                Err("UI_CANVAS: canvas drawing budget of the frame exceeded".into())
            } else if append {
                // Text shapes with the renderer's fonts as it decodes.
                let held = self.renderer.canvases.get(id).cloned();
                let held = held.unwrap_or_else(|| Arc::new(Drawing::empty()));
                held.append_with(&ops, &styles, &texts, base, &mut self.renderer)
            } else {
                Drawing::parse_with(&ops, &styles, &texts, base, &mut self.renderer)
            };
            match drawing {
                Ok(drawing) => {
                    self.renderer.canvases.insert(id, Arc::new(drawing));
                    changed.insert(id);
                }
                Err(error) => log::error!(
                    target: "lingxia_view",
                    "{error} (at <canvas>{}); the drawing was dropped",
                    placed(record)
                ),
            }
        }
        if !changed.is_empty()
            && let Some(retained) = self.retained.as_ref().map(Arc::clone)
        {
            self.retained = Some(retained.with_canvases(
                &changed,
                &self.renderer.canvases,
                &self.renderer.palette,
            )?);
        }
        if !remeasure.is_empty() {
            let ids = remeasure.iter().map(u64::to_string).collect::<Vec<_>>();
            self.canvas_repaint(&format!("[{}]", ids.join(",")))?;
        }
        Ok(())
    }

    /// Runs `paint` again for the canvases `ids` names (a JS array, or `null` for every one):
    /// what it measured has changed. The drawings it queues reach the next frame.
    pub(super) fn canvas_repaint(&self, ids: &str) -> Result<(), String> {
        let source = format!(
            "typeof __lingxiaCanvasRepaint === 'function' && __lingxiaCanvasRepaint({ids})"
        );
        let ran = self.execute(|| {
            self.context
                .eval::<JSValue>(Source::from_bytes(source.as_bytes()))
                .map(|_| ())
                .map_err(|e| crate::engine::js_error(&self.context, e))
        });
        match ran {
            Err(error) if error.starts_with("UI_TIMEOUT:") => Err(error),
            Err(error) => {
                log::error!(target: "lingxia_view", "UI_CANVAS: a canvas repaint failed: {error}");
                Ok(())
            }
            Ok(()) => Ok(()),
        }
    }
}

/// The `<canvas>` element's inherited font size and text-scale cap, before the text scale.
fn base_of(records: &[Record], at: usize) -> (Option<f32>, Option<f32>) {
    use crate::protocol::field;
    let (mut size, mut cap, mut node) = (None, None, Some(at));
    while let Some(index) = node {
        let record = &records[index];
        size = size.or_else(|| record.number(field::FONT_SIZE));
        cap = cap.or_else(|| record.number(field::TEXT_SCALE_MAX));
        node = record.parent;
    }
    (size, cap)
}

/// ` data-testid="…"` or ` key="…"` naming the canvas in a message, as decode places a field.
fn placed(record: &Record) -> String {
    if !record.test_id.is_empty() {
        format!(" data-testid={:?}", record.test_id)
    } else if !record.key.is_empty() {
        format!(" key={:?}", record.key)
    } else {
        String::new()
    }
}

/// The queue, walked out of the isolate with every count bounded before it sizes anything.
fn read_queue(context: &JSContext) -> Result<Vec<Queued>, String> {
    let fail = |e: rong::RongJSError| crate::engine::js_error(context, e);
    let queue: JSArray = context
        .eval(Source::from_bytes(
            "typeof __lingxiaTakeCanvas === 'function' ? __lingxiaTakeCanvas() : []",
        ))
        .map_err(fail)?;
    let len = queue.len().map_err(|e| e.to_string())?;
    if len as usize > limits::CANVAS_OPS {
        return Err("UI_CANVAS: too many drawings queued for one frame".into());
    }
    let mut taken = Vec::with_capacity(len as usize);
    for index in 0..len {
        let entry = array(queue.get_value(index).map_err(fail)?)?;
        if entry.len().map_err(|e| e.to_string())? != 5 {
            return Err("UI_CANVAS: malformed queued drawing".into());
        }
        let id = entry
            .get_value(0)
            .map_err(fail)?
            .to_rust::<f64>()
            .map_err(fail)?;
        if !((1.0..=9_007_199_254_740_991.0).contains(&id) && id.fract() == 0.0) {
            return Err("UI_CANVAS: malformed queued drawing".into());
        }
        let append = entry
            .get_value(1)
            .map_err(fail)?
            .to_rust::<f64>()
            .map_err(fail)?
            == 1.0;
        taken.push(Queued {
            id: id as u64,
            append,
            ops: numbers(entry.get_value(2).map_err(fail)?)?,
            styles: strings(
                entry.get_value(3).map_err(fail)?,
                context,
                limits::CANVAS_STYLE_BYTES,
            )?,
            texts: strings(
                entry.get_value(4).map_err(fail)?,
                context,
                limits::CANVAS_TEXT_BYTES,
            )?,
        });
    }
    Ok(taken)
}

fn array(value: JSValue) -> Result<JSArray, String> {
    value
        .into_object()
        .and_then(JSArray::from_object)
        .ok_or_else(|| "UI_CANVAS: malformed queued drawing".into())
}

/// A drawing's numbers, copied out of its Float64Array once its length is known to fit. Every
/// engine reads a typed array's bytes in place, so no value is converted one by one.
fn numbers(value: JSValue) -> Result<Vec<f64>, String> {
    let ops = value
        .into_object()
        .and_then(JSTypedArray::<f64>::from_object)
        .ok_or("UI_CANVAS: a drawing crosses as a Float64Array")?;
    if ops.len() > limits::CANVAS_VALUES {
        return Err("UI_CANVAS: drawing has too many numbers".into());
    }
    let bytes = ops
        .byte_view()
        .ok_or("UI_CANVAS: the drawing's buffer is gone")?;
    let mut out = Vec::with_capacity(ops.len());
    out.extend(
        bytes
            .chunks_exact(8)
            .map(|value| f64::from_ne_bytes(value.try_into().expect("chunks of eight bytes"))),
    );
    Ok(out)
}

/// A drawing's colour or text table, its count bounded by `bytes` before it is read; the
/// decoder bounds the bytes.
fn strings(value: JSValue, context: &JSContext, bytes: usize) -> Result<Vec<String>, String> {
    let fail = |e: rong::RongJSError| crate::engine::js_error(context, e);
    let styles = array(value)?;
    let len = styles.len().map_err(|e| e.to_string())?;
    if len as usize > bytes {
        return Err("UI_CANVAS: a drawing's table has too many entries".into());
    }
    let mut out = Vec::with_capacity(len as usize);
    for index in 0..len {
        let value = styles.get_value(index).map_err(fail)?;
        if !value.is_string() {
            return Err("UI_CANVAS: malformed queued drawing".into());
        }
        out.push(value.to_rust::<String>().map_err(fail)?);
    }
    Ok(out)
}
