//! `<canvas>` drawings: taken from the isolate beside its frames and kept by canvas id, so a
//! drawing made outside render repaints its canvas without a render or a layout.
use super::*;
use crate::engine::{JSArray, JSContext, JSTypedArray, JSValue};
use crate::protocol::{Record, limits};
use crate::scene::canvas::Drawing;
use std::collections::HashSet;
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

/// Lets the isolate say a drawing waits, so frames take drawings only when there are some.
pub(super) fn install(context: &JSContext, due: &Arc<AtomicBool>) -> Result<(), String> {
    let due = Arc::clone(due);
    let queued = crate::engine::JSFunc::new(context, move || due.store(true, Ordering::Release))
        .map_err(|e| e.to_string())?;
    context
        .global()
        .set("__lingxiaCanvasQueued", queued)
        .map(|_| ())
        .map_err(|e| e.to_string())
}

impl ViewSession {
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
        let shown: HashMap<u64, &Record> = records
            .iter()
            .filter_map(|record| crate::scene::canvas::id_of(record).map(|id| (id, record)))
            .collect();
        let mut changed = HashSet::new();
        let mut work = 0;
        for Queued {
            id,
            append,
            ops,
            styles,
            texts,
        } in taken
        {
            let Some(record) = shown.get(&id) else {
                log::error!(
                    target: "lingxia_view",
                    "UI_CANVAS: a drawing for a canvas no longer shown was dropped"
                );
                continue;
            };
            work += ops.len();
            let drawing = if work > limits::CANVAS_WORK {
                Err("UI_CANVAS: canvas drawing budget of the frame exceeded".into())
            } else if append {
                // Text shapes with the renderer's fonts as it decodes.
                let held = self.renderer.canvases.get(id).cloned();
                let held = held.unwrap_or_else(|| Arc::new(Drawing::empty()));
                held.append_with(&ops, &styles, &texts, &mut self.renderer)
            } else {
                Drawing::parse_with(&ops, &styles, &texts, &mut self.renderer)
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
        Ok(())
    }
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
