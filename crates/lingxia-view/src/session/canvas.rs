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
pub(super) struct Queued {
    id: u64,
    /// On top of what the canvas shows, rather than in its place.
    append: bool,
    ops: Vec<f64>,
    styles: Vec<String>,
    texts: Vec<String>,
    /// `putImageData`'s pixels, unpremultiplied RGBA.
    pixels: Vec<Vec<u8>>,
    /// The bitmaps and canvases it draws, held at the call.
    held: Vec<Option<crate::scene::image::Bitmap>>,
}

/// A `toImage` waiting for its canvas's images to load.
pub(super) struct Picture {
    token: f64,
    id: u64,
    /// Pixels a point; 0 is the device's.
    scale: f64,
    jpeg: bool,
    quality: f64,
    asked: std::time::Instant,
}

/// The `toImage` requests waiting; a hidden page refuses new ones, as no frame would answer them.
#[derive(Default)]
pub(super) struct PictureQueue {
    waiting: Vec<Picture>,
    hidden: bool,
}

pub(super) type Pictures = Arc<Mutex<PictureQueue>>;

/// How long a `toImage` waits for its images before it rejects, and how often it looks again.
#[cfg(not(test))]
const PICTURE_WAIT: Duration = Duration::from_secs(10);
#[cfg(test)]
pub(super) const PICTURE_WAIT: Duration = Duration::from_millis(300);
const PICTURE_POLL: Duration = Duration::from_millis(250);

/// An append chain this long flattens, so a drawing never walks an unbounded history.
const FLATTEN_CHUNKS: usize = 256;
/// Distinct canvas reports kept to say each once.
const REPORTED: usize = 256;

/// Ids of the canvases the committed render animates, as the isolate last said.
pub(super) type Animating = Arc<Mutex<Vec<u64>>>;

/// `measureText`'s native half: the page's fonts and each canvas's font base, shaped through the
/// path `fillText` draws by.
pub(super) struct Measurer {
    fonts: parley::FontContext,
    contexts: parley::LayoutContext<crate::text::RunBrush>,
    pub(super) locale: Option<parley::fontique::Language>,
    pub(super) faces: HashMap<String, Vec<String>>,
    pub(super) theme: crate::text::shape::ThemeFamilies,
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

impl crate::scene::canvas::Shaper for Measurer {
    fn shape(
        &mut self,
        text: &str,
        font: &crate::scene::canvas::Font,
        rtl: bool,
    ) -> crate::scene::canvas::Shaped {
        crate::text::shape::shape_canvas(
            &mut self.fonts,
            &mut self.contexts,
            self.locale,
            &self.faces,
            &self.theme,
            text,
            font,
            rtl,
        )
    }
}

impl Measurer {
    pub(super) fn new(renderer: &crate::layout::Renderer) -> Self {
        Self {
            fonts: renderer.fonts.clone(),
            contexts: parley::LayoutContext::new(),
            locale: renderer.locale,
            faces: renderer.font_faces.clone(),
            theme: renderer.theme_families.clone(),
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
        self.theme = renderer.theme_families.clone();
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
        let bad = || format!("VIEW_CANVAS: malformed measureText font {spec:?}");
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
                &self.theme,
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
        use kurbo::Shape;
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
    pictures: &Pictures,
) -> Result<(), String> {
    let (wake, pictures) = (Arc::clone(due), Arc::clone(pictures));
    let to_image = crate::engine::JSFunc::new(
        context,
        move |token: f64, id: f64, scale: f64, kind: f64, quality: f64| {
            let mut queue = pictures.lock().unwrap_or_else(|e| e.into_inner());
            if queue.hidden {
                return false;
            }
            queue.waiting.push(Picture {
                token,
                id: id as u64,
                scale: if scale.is_finite() {
                    scale.clamp(0.0, 4.0)
                } else {
                    0.0
                },
                jpeg: kind == 1.0,
                quality: if quality.is_finite() {
                    quality.clamp(0.0, 1.0)
                } else {
                    0.92
                },
                asked: std::time::Instant::now(),
            });
            // The next frame answers it.
            wake.store(true, Ordering::Release);
            true
        },
    )
    .map_err(|e| e.to_string())?;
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
        .set("__lingxiaCanvasToImage", to_image)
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
        .zip(display.nodes.iter())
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
    /// `requestAnimationFrame` callbacks held back by the page's state were traced.
    #[cfg(feature = "gpu")]
    held_traced: std::cell::Cell<bool>,
    /// The frame being prepared ran `requestAnimationFrame` or `onFrame` callbacks.
    called: bool,
    /// When frames that ran callbacks were prepared, over the last second.
    called_at: std::collections::VecDeque<Duration>,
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
        // `requestAnimationFrame` callbacks wait for the next frame of a shown page.
        if self.words.marked(crate::engine::words::FRAME) {
            if self.frames_run() {
                return Ok(Wakeup::NextFrame);
            }
            #[cfg(feature = "gpu")]
            if !self.canvas_frames.held_traced.replace(true) {
                crate::webgpu::ring::trace(format_args!(
                    "requestAnimationFrame held: page visible {}, covered {}",
                    self.animations.visible(),
                    self.animations.covered()
                ));
            }
        }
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

    /// When the next frame should look at `toImage` requests: at once to tell an answer, after
    /// the poll interval while one waits, so an idle or still page answers or rejects it.
    pub fn canvas_picture_poll(&self) -> Option<Duration> {
        if !self.canvas_answers.is_empty() || self.canvas_late {
            return Some(Duration::ZERO);
        }
        let waiting = !self.picture_queue().waiting.is_empty();
        waiting.then_some(PICTURE_POLL)
    }

    /// Whether the last prepared frame took a step.
    pub fn take_canvas_stepped(&mut self) -> bool {
        std::mem::take(&mut self.canvas_frames.stepped)
    }

    /// Frames prepared in the second before `now` that ran script frame callbacks; counts the
    /// frame being prepared if it ran any.
    pub(super) fn frame_callbacks(&mut self, now: Duration) -> usize {
        let frames = &mut self.canvas_frames;
        let since = now.saturating_sub(Duration::from_secs(1));
        while frames.called_at.front().is_some_and(|at| *at <= since) {
            frames.called_at.pop_front();
        }
        if std::mem::take(&mut frames.called) && frames.called_at.len() < 1024 {
            frames.called_at.push_back(now);
        }
        frames.called_at.len()
    }

    /// Frame-budget overruns of `onFrame` since the last call.
    pub fn take_canvas_overruns(&mut self) -> u32 {
        std::mem::take(&mut self.canvas_frames.overruns)
    }

    /// Before a frame takes the canvas queue: runs `onFrame` of each animated canvas it shows,
    /// at `time`, the frame's timeline time, and learns when one is next due.
    pub(super) fn canvas_frame(&mut self, time: Duration) -> Result<(), String> {
        self.canvas_frames.called = self.animation_frame()?;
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
        frames.called = true;
        let list = ids.iter().map(u64::to_string).collect::<Vec<_>>().join(",");
        let source = format!("__lingxiaCanvasFrame({ms}, [{list}], {first_only})");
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
            Err(error) if error.starts_with("VIEW_TIMEOUT:") => return Err(error),
            Err(error) => {
                if frames.warned(Kind::Failed) {
                    log::error!(target: "lingxia_view", "VIEW_CANVAS: a canvas frame failed: {error}");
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

    /// Runs the `requestAnimationFrame` callbacks queued before this frame, on a shown page;
    /// tells whether any ran.
    pub(super) fn animation_frame(&mut self) -> Result<bool, String> {
        if !self.frames_run() || !self.words.marked(crate::engine::words::FRAME) {
            return Ok(false);
        }
        let ran = self.execute(|| {
            self.context
                .eval::<f64>(Source::from_bytes("__lingxiaAnimationFrame()"))
                .map_err(|e| crate::engine::js_error(&self.context, e))
        });
        match ran {
            Ok(_) => Ok(true),
            // An interrupted page is discarded as for a render.
            Err(error) if error.starts_with("VIEW_TIMEOUT:") => Err(error),
            Err(error) => {
                log::error!(target: "lingxia_view", "VIEW_FRAME: an animation frame failed: {error}");
                Ok(true)
            }
        }
    }

    pub fn has_picture_writer(&self) -> bool {
        self.canvas_writer.is_some()
    }

    /// Where `toImage` writes its pictures.
    pub fn set_picture_writer(&mut self, writer: crate::platform::PictureWriter) {
        self.canvas_writer = Some(writer);
    }

    /// Whether the isolate queued a drawing that no frame took yet.
    pub fn canvas_due(&self) -> bool {
        self.canvas_due.load(Ordering::Acquire)
    }

    /// Takes the queued drawings for the canvases `records` show and repaints them in the
    /// retained layout. A drawing for a canvas not among them waits for the next commit; one past
    /// a limit is dropped and said once. `settled` says the retained layout is this frame's: only then does a chain flatten.
    pub(super) fn take_canvas(
        &mut self,
        records: &[Record],
        settled: bool,
    ) -> Result<bool, String> {
        if self.canvas_due.swap(false, Ordering::AcqRel) {
            let taken = match self.execute(|| read_queue(&self.context, &self.bitmaps)) {
                Ok(taken) => taken,
                // Only the runtime fills the queue; a malformed one costs the drawings, not the page.
                Err(error) => {
                    log::error!(target: "lingxia_view", "{error}; the queued drawings were dropped");
                    Vec::new()
                }
            };
            self.canvas_deferred.extend(taken);
        }
        if self.canvas_deferred.is_empty() {
            return Ok(false);
        }
        let queued = std::mem::take(&mut self.canvas_deferred);
        self.take_queue(records, queued, settled)
    }

    /// Once this frame's layout is retained: the drawings that waited for it, then the
    /// `toImage` calls whose pictures are ready. `built` says this frame's display is built
    /// already, so a drawing that lands now shows in the next.
    pub(super) fn canvas_settle(&mut self, built: bool) -> Result<(), String> {
        if let Some(records) = self.input_records.clone()
            && self.take_canvas(&records, true)?
            && built
        {
            self.canvas_late = true;
        }
        self.picture_queue().hidden = false;
        self.canvas_pictures()
    }

    /// The View committed `records`: what waited for a canvas it did not mount has nowhere to go.
    pub(super) fn canvas_committed(&mut self, records: &[Record]) {
        if self.canvas_deferred.is_empty() {
            return;
        }
        let shown: HashSet<u64> = records
            .iter()
            .filter_map(crate::scene::canvas::id_of)
            .collect();
        self.canvas_deferred
            .retain(|queued| shown.contains(&queued.id));
    }

    fn take_queue(
        &mut self,
        records: &[Record],
        taken: Vec<Queued>,
        settled: bool,
    ) -> Result<bool, String> {
        let shown: HashMap<u64, usize> = records
            .iter()
            .enumerate()
            .filter_map(|(at, record)| crate::scene::canvas::id_of(record).map(|id| (id, at)))
            .collect();
        let mut changed = HashSet::new();
        let mut remeasure = Vec::new();
        // A canvas whose drawing waits keeps every later one behind it, in order.
        let mut waiting = HashSet::new();
        for queued in taken {
            let id = queued.id;
            if waiting.contains(&id) {
                self.canvas_deferred.push(queued);
                continue;
            }
            let Some(&at) = shown.get(&id) else {
                // A render not committed yet may be mounting it.
                if !queued.append {
                    self.canvas_deferred.retain(|earlier| earlier.id != id);
                }
                self.canvas_deferred.push(queued);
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
            let stream = crate::scene::canvas::Stream {
                ops: &queued.ops,
                names: &queued.styles,
                texts: &queued.texts,
                pixels: &queued.pixels,
                held: &queued.held,
            };
            let mut held = self
                .renderer
                .canvases
                .get(id)
                .cloned()
                .unwrap_or_else(|| Arc::new(Drawing::empty()));
            if queued.append && held.chunks() >= FLATTEN_CHUNKS && settled {
                held = self.flatten(id, &held).unwrap_or(held);
            }
            // Text shapes with the renderer's fonts as it decodes.
            let mut drawing = held.decode(&stream, queued.append, base, &mut self.renderer);
            // Limits bound one append, not the history: what the canvas shows becomes pixels.
            if queued.append
                && drawing
                    .as_ref()
                    .is_err_and(|error| error.contains("across its appends"))
            {
                match self.flatten(id, &held).filter(|_| settled) {
                    Some(flat) => drawing = flat.decode(&stream, true, base, &mut self.renderer),
                    // Pixels only from this frame's bounds and every image it draws.
                    None if !settled
                        || self.image_wait(&held).is_some_and(|(_, failed)| !failed) =>
                    {
                        waiting.insert(id);
                        self.canvas_deferred.push(queued);
                        continue;
                    }
                    None => {}
                }
            }
            if self
                .canvas_measure
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .learn(id, (size, cap))
            {
                remeasure.push(id);
            }
            match drawing {
                Ok(drawing) => {
                    self.renderer.canvases.insert(id, Arc::new(drawing));
                    changed.insert(id);
                }
                Err(error) => {
                    self.canvas_report(format!(
                        "{error} (at <canvas>{}); the previous picture stays",
                        placed(record)
                    ));
                }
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
        Ok(!changed.is_empty())
    }

    /// The first image `drawing` draws that is not bound yet, and whether it failed.
    fn image_wait<'a>(&self, drawing: &'a Drawing) -> Option<(&'a String, bool)> {
        drawing
            .image_sources()
            .iter()
            .find(|source| !self.images.contains_key(*source))
            .map(|source| {
                let request = crate::ImageSource {
                    source: source.clone(),
                    retry_key: String::new(),
                };
                (
                    source,
                    self.image_status.get(&request).is_some_and(Result::is_err),
                )
            })
    }

    fn picture_queue(&self) -> std::sync::MutexGuard<'_, PictureQueue> {
        self.canvas_pictures
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }

    /// The page was hidden: no frame answers a waiting `toImage`, so each rejects now, and new
    /// ones reject until a frame runs again. `true` if one was waiting.
    pub(crate) fn canvas_hidden(&mut self) -> Result<bool, String> {
        let waiting = {
            let mut queue = self.picture_queue();
            queue.hidden = true;
            std::mem::take(&mut queue.waiting)
        };
        let rejected = !waiting.is_empty();
        self.canvas_answers
            .extend(waiting.into_iter().map(|picture| {
                (
                    picture.token,
                    Err(
                        "VIEW_CANVAS: toImage: the page was hidden before the picture was ready"
                            .into(),
                    ),
                )
            }));
        self.canvas_answer()?;
        Ok(rejected)
    }

    /// Says a canvas problem once: a drawing that keeps failing fails the same way each frame.
    /// Past the kept count it stays silent rather than say one every frame; `true` if it spoke.
    pub(super) fn canvas_report(&mut self, message: String) -> bool {
        if self.canvas_reported.len() >= REPORTED || !self.canvas_reported.insert(message.clone()) {
            return false;
        }
        log::error!(target: "lingxia_view", "{message}");
        true
    }

    /// `held` as one raster at the device scale, colours as they resolve now; `None` when the
    /// canvas is not laid out yet.
    fn flatten(&self, id: u64, held: &Drawing) -> Option<Arc<Drawing>> {
        // A loading image would be lost from the pixels for good.
        if self.image_wait(held).is_some_and(|(_, failed)| !failed) {
            return None;
        }
        let retained = self.retained.as_ref()?;
        let (inks, bounds) = retained
            .canvas_inks(id, held, &self.renderer.palette)?
            .ok()?;
        let scale = self.viewport.map_or(1.0, |viewport| f64::from(viewport.2));
        let size = [f64::from(bounds[2]), f64::from(bounds[3])];
        let pixels = crate::renderer::canvas_raster::rasterize_canvas(
            held,
            &inks,
            &self.images,
            size,
            scale,
        )
        .ok()?;
        Some(Arc::new(Drawing::flattened(
            crate::scene::image::Bitmap::from_pixels(pixels),
            scale,
        )))
    }

    /// Answers each waiting `toImage` whose canvas has every image it draws.
    fn canvas_pictures(&mut self) -> Result<(), String> {
        let waiting = std::mem::take(&mut self.picture_queue().waiting);
        if waiting.is_empty() {
            return Ok(());
        }
        let mut still = Vec::new();
        let mut answers = Vec::new();
        for picture in waiting {
            match self.picture(&picture) {
                Ok(None) if picture.asked.elapsed() >= PICTURE_WAIT => answers.push((
                    picture.token,
                    Err(format!(
                        "VIEW_CANVAS: toImage: the picture was not ready within {:?}",
                        PICTURE_WAIT
                    )),
                )),
                Ok(None) => still.push(picture),
                Ok(Some(path)) => answers.push((picture.token, Ok(path))),
                Err(error) => answers.push((picture.token, Err(error))),
            }
        }
        self.picture_queue().waiting.extend(still);
        self.canvas_answers.extend(answers);
        Ok(())
    }

    /// Tells the page the pictures answered since the last frame. Before a render, not after
    /// it: a promise settling during the frame would set state that frame's commit swallows.
    pub(super) fn canvas_answer(&mut self) -> Result<(), String> {
        self.canvas_late = false;
        for (token, answer) in std::mem::take(&mut self.canvas_answers) {
            let (path, error) = match answer {
                Ok(path) => (serde_json::to_string(&path), Ok("null".into())),
                Err(error) => (Ok("null".into()), serde_json::to_string(&error)),
            };
            let (path, error) = (
                path.map_err(|e| e.to_string())?,
                error.map_err(|e: serde_json::Error| e.to_string())?,
            );
            let source = format!("__lingxiaCanvasPicture({token}, {path}, {error})");
            let ran = self.execute(|| {
                self.context
                    .eval::<JSValue>(Source::from_bytes(source.as_bytes()))
                    .map(|_| ())
                    .map_err(|e| crate::engine::js_error(&self.context, e))
            });
            if let Err(error) = ran {
                if error.starts_with("VIEW_TIMEOUT:") {
                    return Err(error);
                }
                log::error!(target: "lingxia_view", "VIEW_CANVAS: a picture's answer failed: {error}");
            }
        }
        Ok(())
    }

    /// The written picture's path, `None` while an image it draws is loading.
    fn picture(&self, picture: &Picture) -> Result<Option<String>, String> {
        let Some(retained) = &self.retained else {
            return Ok(None);
        };
        let Some((drawing, inks, bounds)) = retained.canvas(picture.id) else {
            // Mounted by the render this frame laid out: the next layout retains it.
            let mounted = self.input_records.as_deref().is_some_and(|records| {
                records
                    .iter()
                    .any(|record| crate::scene::canvas::id_of(record) == Some(picture.id))
            });
            return if mounted {
                Ok(None)
            } else {
                Err("VIEW_CANVAS: toImage needs its canvas on the page".into())
            };
        };
        // Its own drawings still on their way land first.
        if self
            .canvas_deferred
            .iter()
            .any(|queued| queued.id == picture.id)
        {
            return Ok(None);
        }
        if let Some((source, failed)) = self.image_wait(drawing) {
            return if failed {
                Err(format!(
                    "VIEW_CANVAS: toImage: the image {source:?} failed to load"
                ))
            } else {
                Ok(None)
            };
        }
        let scale = if picture.scale > 0.0 {
            picture.scale
        } else {
            self.viewport.map_or(1.0, |viewport| f64::from(viewport.2))
        };
        let size = [f64::from(bounds[2]), f64::from(bounds[3])];
        let pixels = crate::renderer::canvas_raster::rasterize_canvas(
            drawing,
            inks,
            &self.images,
            size,
            scale,
        )?;
        let (bytes, extension) = encode_picture(pixels, picture.jpeg, picture.quality)?;
        let writer = self
            .canvas_writer
            .as_ref()
            .ok_or("VIEW_CANVAS: this host keeps no pictures")?;
        writer(&bytes, extension).map(Some)
    }

    /// A font loaded: canvases drawn through a handle shape their text again from what they
    /// recorded; a flattened part keeps its pixels.
    pub(super) fn canvas_reshape(&mut self) {
        let mut store = std::mem::take(&mut self.renderer.canvases);
        for drawing in store.drawings_mut() {
            if !drawing.has_text() {
                continue;
            }
            match drawing.reshaped(&mut self.renderer) {
                Ok(fresh) => *drawing = Arc::new(fresh),
                Err(error) => {
                    log::error!(target: "lingxia_view", "{error}; the text keeps its old shape")
                }
            }
        }
        self.renderer.canvases = store;
    }

    /// Runs `paint` again for the canvases `ids` names (a JS array, or `null` for every one):
    /// what it measured has changed. The drawings it queues reach the next frame.
    pub(super) fn canvas_repaint(&self, ids: &str) -> Result<(), String> {
        let source = format!("__lingxiaCanvasRepaint({ids})");
        let ran = self.execute(|| {
            self.context
                .eval::<JSValue>(Source::from_bytes(source.as_bytes()))
                .map(|_| ())
                .map_err(|e| crate::engine::js_error(&self.context, e))
        });
        match ran {
            Err(error) if error.starts_with("VIEW_TIMEOUT:") => Err(error),
            Err(error) => {
                log::error!(target: "lingxia_view", "VIEW_CANVAS: a canvas repaint failed: {error}");
                Ok(())
            }
            Ok(()) => Ok(()),
        }
    }
}

/// The picture as PNG, or as JPEG over black as the standard composes a format without alpha.
pub(super) fn encode_picture(
    pixels: crate::pixmap::Pixmap,
    jpeg: bool,
    quality: f64,
) -> Result<(Vec<u8>, &'static str), String> {
    use peniko::ImageAlphaType;
    let (w, h) = (u32::from(pixels.width()), u32::from(pixels.height()));
    let mut out = Vec::new();
    if jpeg {
        // Premultiplied colour is exactly the colour over black.
        let rgba = pixels.take_rgba8(ImageAlphaType::AlphaPremultiplied);
        let rgb: Vec<u8> = rgba
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|pixel| [pixel[0], pixel[1], pixel[2]])
            .collect();
        image::codecs::jpeg::JpegEncoder::new_with_quality(
            &mut out,
            (quality * 100.0).round().clamp(1.0, 100.0) as u8,
        )
        .encode(&rgb, w, h, image::ExtendedColorType::Rgb8)
        .map_err(|e| format!("VIEW_CANVAS: toImage: {e}"))?;
        Ok((out, "jpg"))
    } else {
        let rgba = pixels.take_rgba8(ImageAlphaType::Alpha);
        image::ImageEncoder::write_image(
            image::codecs::png::PngEncoder::new(&mut out),
            &rgba,
            w,
            h,
            image::ExtendedColorType::Rgba8,
        )
        .map_err(|e| format!("VIEW_CANVAS: toImage: {e}"))?;
        Ok((out, "png"))
    }
}

/// The `<canvas>` element's inherited font size and text-scale cap, before the text scale.
fn base_of(records: &[Record], at: usize) -> (Option<f32>, Option<f32>) {
    use crate::protocol::field;
    let (mut size, mut cap, mut node) = (None, None, Some(at));
    while let Some(index) = node {
        let record = &records[index];
        size = size.or_else(|| record.number(field::FONT_SIZE));
        cap = cap.or_else(|| record.number(field::MAX_TEXT_SCALE));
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
fn read_queue(context: &JSContext, store: &super::bitmaps::Bitmaps) -> Result<Vec<Queued>, String> {
    let fail = |e: rong::RongJSError| crate::engine::js_error(context, e);
    let queue: JSArray = context.hook("__lingxiaTakeCanvas").map_err(fail)?;
    let len = queue.len().map_err(|e| e.to_string())?;
    if len as usize > limits::CANVAS_OPS {
        return Err("VIEW_CANVAS: too many drawings queued for one frame".into());
    }
    let mut taken = Vec::with_capacity(len as usize);
    for index in 0..len {
        let entry = array(queue.get_value(index).map_err(fail)?)?;
        if entry.len().map_err(|e| e.to_string())? != 8 {
            return Err("VIEW_CANVAS: malformed queued drawing".into());
        }
        let id = entry
            .get_value(0)
            .map_err(fail)?
            .to_rust::<f64>()
            .map_err(fail)?;
        if !((1.0..=9_007_199_254_740_991.0).contains(&id) && id.fract() == 0.0) {
            return Err("VIEW_CANVAS: malformed queued drawing".into());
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
            pixels: pixel_buffers(entry.get_value(5).map_err(fail)?, context)?,
            held: super::bitmaps::held(&numbers(entry.get_value(6).map_err(fail)?)?, store),
        });
    }
    Ok(taken)
}

fn array(value: JSValue) -> Result<JSArray, String> {
    value
        .into_object()
        .and_then(JSArray::from_object)
        .ok_or_else(|| "VIEW_CANVAS: malformed queued drawing".into())
}

/// A drawing's numbers, copied out of its Float64Array once its length is known to fit. Every
/// engine reads a typed array's bytes in place, so no value is converted one by one.
pub(super) fn numbers(value: JSValue) -> Result<Vec<f64>, String> {
    let ops = value
        .into_object()
        .and_then(JSTypedArray::<f64>::from_object)
        .ok_or("VIEW_CANVAS: a drawing crosses as a Float64Array")?;
    if ops.len() > limits::CANVAS_VALUES {
        return Err("VIEW_CANVAS: drawing has too many numbers".into());
    }
    let bytes = ops
        .byte_view()
        .ok_or("VIEW_CANVAS: the drawing's buffer is gone")?;
    let mut out = Vec::with_capacity(ops.len());
    out.extend(
        bytes
            .as_chunks::<8>()
            .0
            .iter()
            .map(|value| f64::from_ne_bytes(*value)),
    );
    Ok(out)
}

/// `putImageData`'s buffers, their total bounded before any is copied.
pub(super) fn pixel_buffers(value: JSValue, context: &JSContext) -> Result<Vec<Vec<u8>>, String> {
    let fail = |e: rong::RongJSError| crate::engine::js_error(context, e);
    let list = array(value)?;
    let len = list.len().map_err(|e| e.to_string())?;
    if len as usize > limits::CANVAS_OPS {
        return Err("VIEW_CANVAS: a drawing puts too many images".into());
    }
    let (mut out, mut total) = (Vec::with_capacity(len as usize), 0usize);
    for index in 0..len {
        let pixels = list
            .get_value(index)
            .map_err(fail)?
            .into_object()
            .and_then(JSTypedArray::<rong_core::Uint8Clamped>::from_object)
            .ok_or("VIEW_CANVAS: pixels cross as a Uint8ClampedArray")?;
        total += pixels.len();
        if total > limits::CANVAS_PIXEL_BYTES {
            return Err("VIEW_CANVAS: a drawing puts too many pixels".into());
        }
        let bytes = pixels
            .byte_view()
            .ok_or("VIEW_CANVAS: the pixels' buffer is gone")?;
        out.push(bytes.to_vec());
    }
    Ok(out)
}

/// A drawing's colour or text table, its count bounded by `bytes` before it is read; the
/// decoder bounds the bytes.
pub(super) fn strings(
    value: JSValue,
    context: &JSContext,
    bytes: usize,
) -> Result<Vec<String>, String> {
    let fail = |e: rong::RongJSError| crate::engine::js_error(context, e);
    let styles = array(value)?;
    let len = styles.len().map_err(|e| e.to_string())?;
    if len as usize > bytes {
        return Err("VIEW_CANVAS: a drawing's table has too many entries".into());
    }
    let mut out = Vec::with_capacity(len as usize);
    for index in 0..len {
        let value = styles.get_value(index).map_err(fail)?;
        if !value.is_string() {
            return Err("VIEW_CANVAS: malformed queued drawing".into());
        }
        out.push(value.to_rust::<String>().map_err(fail)?);
    }
    Ok(out)
}
