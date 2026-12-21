//! Frame times of compiled View pages on the host, driven the way a device drives them: the
//! first render, then every frame a timer turn, a Logic state tick and, every other frame, a
//! press on one of the frame's controls, then layout, compose and the between-frame GC.
//!
//! ```text
//! LXV_PAGES=dist/pages/a/index.js;dist/pages/b/index.js \
//!   cargo run --release -p lingxia-view --example frame_bench [--features quickjs-jit]
//! ```
//!
//! `LXV_PAGES` is a list in the platform's PATH syntax (`;` on Windows, `:` elsewhere). A page
//! loads `lx:view/*` chunks from the nearest `_view` directory above it. `LXV_FRAMES` (300),
//! `LXV_PASSES` (1) and `LXV_STATE` (a JSON object merged into every tick) size the run;
//! `LXV_VERBOSE=1` prints every failed frame and press. Pages run on a thread with
//! `LXV_STACK_MB` (8) of stack: Rong sizes QuickJS's stack limit from the thread it starts on,
//! and the main thread's 1 MiB on Windows is less than a host's executor threads have.
//!
//! `node scripts/bench/quickjs-jit.mjs` builds it with and without the JIT and compares the
//! two on the standard pages, here or on an Android phone. One `VIEW key=value ...` line per
//! page and pass: `first_ms` is the first frame, `cold10_ms` the mean of the next 10,
//! `steady_ms` the median of the last third, `idle_mean_ms` the between-frame GC. `mode` says
//! whether this build has the QuickJS JIT (`--features quickjs-jit`) or only the interpreter.

use lingxia_view::session::state::StateWrite;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

fn median_ms(values: &[u64]) -> f64 {
    let mut v = values.to_vec();
    v.sort_unstable();
    v.get(v.len() / 2).copied().unwrap_or(0) as f64 / 1000.0
}

fn mean_ms(values: &[u64]) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    values.iter().sum::<u64>() as f64 / values.len() as f64 / 1000.0
}

fn p95_ms(values: &[u64]) -> f64 {
    let mut v = values.to_vec();
    v.sort_unstable();
    let index = ((v.len() as f64 - 1.0) * 0.95).round() as usize;
    v.get(index).copied().unwrap_or(0) as f64 / 1000.0
}

fn env_or<T: std::str::FromStr>(name: &str, default: T) -> T {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

fn chunk_loader(page: &Path) -> Option<lingxia_view::ChunkLoader> {
    let dist = page
        .ancestors()
        .find(|dir| dir.join("_view").is_dir())?
        .to_path_buf();
    Some(std::sync::Arc::new(move |path: &str| {
        std::fs::read_to_string(dist.join(path)).map_err(|_| lingxia_view::ChunkLoadError::NotFound)
    }))
}

/// Per-frame times in microseconds: total, view eval, transfer, decode, layout, compose.
type Sample = [u64; 6];

struct Run {
    create_us: u64,
    samples: Vec<Sample>,
    idle: Vec<u64>,
    nodes: usize,
    clicks: u64,
    click_errors: u64,
    frame_errors: u64,
    timer_turns: u64,
}

fn run_page(
    source: &str,
    chunks: Option<&lingxia_view::ChunkLoader>,
    frames: u64,
) -> Result<Run, Box<dyn std::error::Error>> {
    let state: serde_json::Value = std::env::var("LXV_STATE")
        .ok()
        .map_or(Ok(serde_json::json!({})), |s| serde_json::from_str(&s))?;
    let verbose = std::env::var_os("LXV_VERBOSE").is_some();
    let (width, height, scale) = (414u16, 896u16, 2.0f32);
    let created = Instant::now();
    let mut page = match chunks {
        Some(chunks) => lingxia_view::ViewSession::new_with_chunks(source, false, chunks.clone())?,
        None => lingxia_view::ViewSession::new(source)?,
    };
    let create_us = created.elapsed().as_micros() as u64;
    let facts = lingxia_view::platform::DeviceFacts {
        width: (f32::from(width) * scale) as u32,
        height: (f32::from(height) * scale) as u32,
        scale,
        os: std::env::consts::OS.into(),
        locale: "en".into(),
        animation_scale: 1.0,
        ..Default::default()
    };
    let environment = facts.environment().ok_or("environment")?.value;
    page.set_environment(serde_json::to_value(environment)?)?;
    let (pw, ph) = (width * scale as u16, height * scale as u16);
    let surface = lingxia_view::session::lifecycle::SurfaceTicket::new(1);
    page.set_animation_surface(Some(surface), Duration::ZERO)?;

    let mut run = Run {
        create_us,
        samples: Vec::new(),
        idle: Vec::new(),
        nodes: 0,
        clicks: 0,
        click_errors: 0,
        frame_errors: 0,
        timer_turns: 0,
    };
    let mut refused = std::collections::HashSet::new();
    let mut handles = Vec::new();
    for frame in 0..frames {
        page.set_shown_time(frame as f64 * 16.667);
        let started = Instant::now();
        let mut event_us = 0;
        if frame > 0 {
            if page.run_timers().unwrap_or(false) {
                run.timer_turns += 1;
            }
            if !handles.is_empty() && frame % 2 == 0 {
                let pick = (frame as usize * 7) % handles.len();
                if !refused.contains(&pick) {
                    match page.click(page.generation(), handles[pick]) {
                        Ok(true) => run.clicks += 1,
                        Ok(false) => {}
                        Err(error) => {
                            run.click_errors += 1;
                            refused.insert(pick);
                            if verbose {
                                eprintln!("press {pick}: {error}");
                            }
                        }
                    }
                }
            }
            event_us = started.elapsed().as_micros() as u64;
        }
        let mut data = state.clone();
        data["tick"] = frame.into();
        page.write_state(StateWrite::Snapshot {
            rev: frame + 1,
            state: data,
        })?;
        let now = Duration::from_micros(frame * 16_667);
        let built = page.prepare_view_animated(pw, ph, scale, true, None, now, Ok);
        let _ = page.animation_presented(surface, page.generation(), now);
        match built {
            Ok(display) => {
                handles = display
                    .nodes
                    .iter()
                    .filter_map(|n| n.on_click.or(n.on_press))
                    .collect();
                run.nodes = display.nodes.len();
            }
            Err(error) => {
                run.frame_errors += 1;
                if verbose || frame == 0 {
                    eprintln!("frame {frame}: {error}");
                }
                if frame == 0 || error.contains("VIEW_TIMEOUT") {
                    break;
                }
            }
        }
        let m = page.frame_metrics();
        run.samples.push([
            m.total_us + event_us,
            m.view_eval_us + event_us,
            m.view_transfer_us,
            m.view_decode_us,
            m.layout_us,
            m.compose_us,
        ]);
        let started = Instant::now();
        page.collect_between_frames();
        run.idle.push(started.elapsed().as_micros() as u64);
    }
    Ok(run)
}

fn main() -> Result<(), String> {
    let stack_mb = env_or("LXV_STACK_MB", 8usize);
    std::thread::Builder::new()
        .name("view".into())
        .stack_size(stack_mb << 20)
        .spawn(|| bench().map_err(|e| e.to_string()))
        .map_err(|e| e.to_string())?
        .join()
        .map_err(|_| "the bench thread panicked".to_string())?
}

fn bench() -> Result<(), Box<dyn std::error::Error>> {
    let pages: Vec<PathBuf> =
        std::env::split_paths(&std::env::var_os("LXV_PAGES").ok_or("set LXV_PAGES")?)
            .filter(|p| !p.as_os_str().is_empty())
            .collect();
    let frames = env_or("LXV_FRAMES", 300u64).max(12);
    let passes = env_or("LXV_PASSES", 1usize);
    let mode = if cfg!(feature = "quickjs-jit") {
        "jit"
    } else {
        "interp"
    };
    for (index, path) in pages.iter().enumerate() {
        let source = std::fs::read_to_string(path)?;
        let chunks = chunk_loader(path);
        let name = path
            .parent()
            .and_then(Path::file_name)
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        for _ in 0..passes {
            let run = run_page(&source, chunks.as_ref(), frames)?;
            if run.samples.len() < 12 {
                eprintln!("{name}: only {} frames rendered", run.samples.len());
                continue;
            }
            let column = |range: std::ops::Range<usize>, c: usize| -> Vec<u64> {
                run.samples[range].iter().map(|s| s[c]).collect()
            };
            let n = run.samples.len();
            let steady = n - n / 3..n;
            println!(
                "VIEW page={index}:{name} bytes={} mode={mode} create_ms={:.3} first_ms={:.3} first_eval_ms={:.3} \
                 cold10_ms={:.3} cold10_max_ms={:.3} steady_ms={:.3} steady_p95_ms={:.3} steady_eval_ms={:.3} \
                 steady_transfer_ms={:.3} steady_decode_ms={:.3} steady_layout_ms={:.3} steady_compose_ms={:.3} \
                 idle_mean_ms={:.3} idle_max_ms={:.3} nodes={} clicks={} click_errors={} frame_errors={} timers={} frames={n}",
                source.len(),
                run.create_us as f64 / 1000.0,
                run.samples[0][0] as f64 / 1000.0,
                run.samples[0][1] as f64 / 1000.0,
                mean_ms(&column(1..11, 0)),
                column(1..11, 0).iter().max().copied().unwrap_or(0) as f64 / 1000.0,
                median_ms(&column(steady.clone(), 0)),
                p95_ms(&column(steady.clone(), 0)),
                median_ms(&column(steady.clone(), 1)),
                median_ms(&column(steady.clone(), 2)),
                median_ms(&column(steady.clone(), 3)),
                median_ms(&column(steady.clone(), 4)),
                median_ms(&column(steady.clone(), 5)),
                mean_ms(&run.idle),
                run.idle.iter().max().copied().unwrap_or(0) as f64 / 1000.0,
                run.nodes,
                run.clicks,
                run.click_errors,
                run.frame_errors,
                run.timer_turns,
            );
        }
    }
    Ok(())
}
