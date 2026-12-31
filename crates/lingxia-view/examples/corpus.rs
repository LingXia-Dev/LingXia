//! Renders compiled View pages headlessly for the corpus: deterministic cost counters per
//! page and viewport, informative timings, optional PNGs, a hash of the CPU-rendered frame, and
//! how far the same frame rendered through the composition plan differs from it.
//! Driven by packages/lingxia-view/corpus/run.mjs.
//!   cargo run -p lingxia-view --example corpus -- jobs.json results.json

use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
struct Job {
    id: String,
    module: String,
    width: u16,
    height: u16,
    scale: f32,
    dark: bool,
    #[serde(default)]
    locale: Option<String>,
    #[serde(default)]
    state: Option<Value>,
    #[serde(default)]
    png: Option<String>,
    /// Writes the frame's node snapshots, as adapters receive them.
    #[serde(default)]
    nodes: Option<String>,
    /// Directory an `<image src>` resolves against.
    #[serde(default)]
    root: Option<String>,
    /// Rasterizes the frame and reports its hash.
    #[serde(default)]
    hash: bool,
    /// Also renders the frame through the composition plan and reports its largest byte
    /// difference from the flat frame; writes it here, with a diff image beside it on a miss.
    #[serde(default)]
    composed: Option<String>,
}

/// Bytes the composed frame may differ by: one more premultiplied rounding than the flat one.
const COMPOSED_TOLERANCE: u8 = 2;

/// The composed frame against the flat one: `{maxDiff, overBytes}`, and on a miss a diff image
/// (each channel's difference, scaled 8×, opaque) next to the composed PNG.
fn compare_composed(
    flat: &lingxia_view::pixmap::Pixmap,
    composed: lingxia_view::pixmap::Pixmap,
    path: &str,
) -> Result<Value, String> {
    if (flat.width(), flat.height()) != (composed.width(), composed.height()) {
        return Err(format!(
            "composed frame is {}x{}, flat {}x{}",
            composed.width(),
            composed.height(),
            flat.width(),
            flat.height()
        ));
    }
    let (mut max, mut over) = (0u8, 0usize);
    let mut diff = lingxia_view::pixmap::Pixmap::new(flat.width(), flat.height());
    for ((a, b), out) in flat
        .data_as_u8_slice()
        .as_chunks::<4>()
        .0
        .iter()
        .zip(composed.data_as_u8_slice().as_chunks::<4>().0)
        .zip(diff.data_as_u8_slice_mut().as_chunks_mut::<4>().0)
    {
        for channel in 0..4 {
            let d = a[channel].abs_diff(b[channel]);
            max = max.max(d);
            over += usize::from(d > COMPOSED_TOLERANCE);
            if channel < 3 {
                out[channel] = d.saturating_mul(8);
            }
        }
        out[3] = 255;
    }
    std::fs::write(path, composed.into_png().map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    if over > 0 {
        let png = diff.into_png().map_err(|e| e.to_string())?;
        std::fs::write(path.replace(".png", ".diff.png"), png).map_err(|e| e.to_string())?;
    }
    Ok(json!({ "maxDiff": max, "overBytes": over }))
}

/// The frame's identity: SHA-256 over its size and RGBA bytes.
fn frame_hash(frame: &lingxia_view::pixmap::Pixmap) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(frame.width().to_be_bytes());
    hasher.update(frame.height().to_be_bytes());
    hasher.update(frame.data_as_u8_slice());
    hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn session(job: &Job, source: &str) -> Result<lingxia_view::ViewSession, String> {
    let mut page = lingxia_view::ViewSession::new(source)?;
    let facts = lingxia_view::platform::DeviceFacts {
        width: (f32::from(job.width) * job.scale) as u32,
        height: (f32::from(job.height) * job.scale) as u32,
        scale: job.scale,
        os: "unknown".into(),
        dark: job.dark,
        locale: job.locale.clone().unwrap_or_else(|| "en".into()),
        animation_scale: 1.0,
        // `__pointer: "fine"` renders the desktop look (popovers, hover).
        fine_pointer: job.state.as_ref().and_then(|s| s["__pointer"].as_str()) == Some("fine"),
        // `__textScale: 2` renders at twice the text size.
        text_scale: job
            .state
            .as_ref()
            .and_then(|s| s["__textScale"].as_f64())
            .map(|scale| vec![[0.0, 0.0], [16384.0, 16384.0 * scale as f32]]),
        ..Default::default()
    };
    let mut env = facts.environment().ok_or("environment")?.value;
    env.can_dock = false;
    page.set_environment(serde_json::to_value(env).map_err(|e| e.to_string())?)?;
    if let Some(state) = &job.state {
        page.write_state(lingxia_view::session::state::StateWrite::Snapshot {
            rev: 0,
            state: state.clone(),
        })?;
    }
    Ok(page)
}

/// A page with motion needs a presentation surface; its first frame samples time zero and a
/// later frame samples `at`, so a state's `__time` (ms) pins an animation mid-flight.
fn layout(
    page: &mut lingxia_view::ViewSession,
    width: u16,
    height: u16,
    scale: f32,
    at: std::time::Duration,
) -> Result<lingxia_view::DisplayList, String> {
    match page.layout(width, height, scale) {
        Err(error) if error.contains("requires animation presentation scheduling") => {
            let zero = std::time::Duration::ZERO;
            let surface = lingxia_view::session::lifecycle::SurfaceTicket::new(1);
            page.set_animation_surface(Some(surface), zero)?;
            let first = page.prepare_view_animated(width, height, scale, true, None, zero, Ok)?;
            if at.is_zero() {
                return Ok(first);
            }
            // Time runs from the first frame's presentation.
            page.animation_presented(surface, page.generation(), zero)?;
            page.prepare_view_animated(width, height, scale, false, None, at, Ok)
        }
        other => other,
    }
}

fn run(job: &Job) -> Result<Value, String> {
    let source = std::fs::read_to_string(&job.module).map_err(|e| e.to_string())?;
    let (width, height) = (
        (f32::from(job.width) * job.scale) as u16,
        (f32::from(job.height) * job.scale) as u16,
    );
    let mut page = session(job, &source)?;
    let at = std::time::Duration::from_millis(
        job.state
            .as_ref()
            .and_then(|s| s["__time"].as_u64())
            .unwrap_or(0),
    );
    let mut display = layout(&mut page, width, height, job.scale, at)?;
    // `__picker: "<data-testid>"` opens the View's picker on that editor, as a tap would.
    if let Some(test_id) = job.state.as_ref().and_then(|s| s["__picker"].as_str()) {
        let node = display
            .nodes
            .iter()
            .find(|node| node.test_id == test_id)
            .ok_or_else(|| format!("__picker: no node {test_id}"))?;
        let (identity, select) = (node.identity.clone(), node.select.is_some());
        let opened = if select {
            page.open_select_now(&identity)?
        } else {
            page.open_picker_now(&identity, Some("2026-10-29"))?
        };
        if !opened {
            return Err(format!("__picker: {test_id} is no date or time editor"));
        }
        display = layout(&mut page, width, height, job.scale, at)?;
    }
    // Sources load from disk, decoded for the boxes they are drawn in, as a host's loader
    // delivers them.
    if let Some(root) = &job.root {
        let mut loaded = false;
        let buckets = display.image_buckets();
        for src in page.image_sources() {
            let bytes = std::fs::read(std::path::Path::new(root).join(&src))
                .map_err(|e| format!("{src}: {e}"))?;
            let bucket = buckets
                .get(&src)
                .copied()
                .unwrap_or(lingxia_view::scene::image::Bucket::FULL);
            loaded |= page.load_image_to(&src, &bytes, bucket)?;
        }
        if loaded {
            display = layout(&mut page, width, height, job.scale, at)?;
        }
    }
    let cost = display.cost();
    let metrics = page.frame_metrics().clone();
    if let Some(path) = &job.nodes {
        let json = serde_json::to_string_pretty(&display.nodes).map_err(|e| e.to_string())?;
        std::fs::write(path, json).map_err(|e| e.to_string())?;
    }
    // `CORPUS_RASTER=<n>`: also the median of n CPU rasterizations of the frame, reusing one
    // page's scratch as an adapter does.
    let raster_us = match std::env::var("CORPUS_RASTER")
        .ok()
        .and_then(|n| n.parse::<usize>().ok())
    {
        Some(n) if n > 0 => {
            let mut scratch = lingxia_view::renderer::cpu::Scratch::default();
            let mut raster = Vec::new();
            let relayout = std::env::var_os("CORPUS_RELAYOUT").is_some();
            for _ in 0..n {
                let copy = if relayout {
                    layout(&mut page, width, height, job.scale, at)?
                } else {
                    display.clone()
                };
                let start = std::time::Instant::now();
                let frame = copy.rasterize_with(&mut scratch)?;
                raster.push(start.elapsed().as_micros() as u64);
                // Kept pixels let an unchanged frame draw nothing; `CORPUS_FULL` draws each whole,
                // over the pixels a host recycles; `CORPUS_WARM` too, but with the backdrops it
                // kept, as a page shown again.
                scratch.recycle(frame.pixels);
                if std::env::var_os("CORPUS_FULL").is_some() {
                    scratch.forget_previous();
                } else if std::env::var_os("CORPUS_WARM").is_some() {
                    scratch.forget_frame();
                }
            }
            raster.sort_unstable();
            Value::from(raster[n / 2])
        }
        _ => Value::Null,
    };
    let mut hash = Value::Null;
    let mut composed = Value::Null;
    if job.png.is_some() || job.hash || job.composed.is_some() {
        let frame = match &job.composed {
            Some(path) => {
                let frame = display.clone().rasterize()?;
                let other = display.rasterize_composited()?;
                composed = compare_composed(&frame.pixels, other.pixels, path)?;
                frame
            }
            None => display.rasterize()?,
        };
        if job.hash {
            hash = frame_hash(&frame.pixels).into();
        }
        if let Some(path) = &job.png {
            let png = frame.pixels.into_png().map_err(|e| e.to_string())?;
            std::fs::write(path, png).map_err(|e| e.to_string())?;
        }
    }
    // Timings are informative: the median of five cold frames.
    let mut times = Vec::new();
    for _ in 0..5 {
        let mut cold = session(job, &source)?;
        layout(&mut cold, width, height, job.scale, at)?;
        times.push(cold.frame_metrics().total_us);
    }
    times.sort_unstable();
    Ok(json!({
        "rasterUs": raster_us,
        "cost": cost,
        "layoutPasses": metrics.layout_passes,
        "viewPasses": metrics.view_passes,
        "wireValues": metrics.wire_values,
        "medianUs": times[2],
        "hash": hash,
        "composed": composed,
    }))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    let jobs: Vec<Job> = serde_json::from_str(&std::fs::read_to_string(&args[1])?)?;
    let results: Vec<Value> = jobs
        .iter()
        .map(|job| match run(job) {
            Ok(mut result) => {
                result["id"] = job.id.clone().into();
                result
            }
            Err(error) => json!({"id": job.id, "error": error}),
        })
        .collect();
    std::fs::write(&args[2], serde_json::to_string_pretty(&results)?)?;
    Ok(())
}
