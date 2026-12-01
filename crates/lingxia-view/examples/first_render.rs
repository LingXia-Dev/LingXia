//! Times a compiled View page's first frame in fresh sessions, as a page open does on a device.
//!   cargo run --release -p lingxia-view --example first_render -- page.js [runs] [state-json]
//! A page from an lxapp's `dist/` loads its `_view/` chunks from there.

fn median(values: &mut [u64]) -> f64 {
    values.sort_unstable();
    values[values.len() / 2] as f64 / 1000.0
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    let source = std::fs::read_to_string(args.get(1).ok_or("usage: first_render page.js [runs]")?)?;
    let runs: usize = args.get(2).map_or(Ok(10), |r| r.parse())?;
    let state: serde_json::Value = args
        .get(3)
        .map_or(Ok(serde_json::json!({})), |s| serde_json::from_str(s))?;
    let dist = std::path::Path::new(&args[1])
        .ancestors()
        .find(|dir| dir.join("_view").is_dir())
        .map(std::path::Path::to_path_buf);
    let chunks: Option<lingxia_view::ChunkLoader> = dist.map(|dist| {
        std::sync::Arc::new(move |path: &str| {
            std::fs::read_to_string(dist.join(path))
                .map_err(|_| lingxia_view::ChunkLoadError::NotFound)
        }) as lingxia_view::ChunkLoader
    });
    let (width, height, scale) = (414u16, 896u16, 2.0f32);
    lingxia_view::engine::enable_dev_globals();
    let names = [
        "create", "eval", "render", "resolve", "encode", "layout", "total",
    ];
    let mut samples: Vec<Vec<u64>> = vec![Vec::new(); names.len()];
    let mut nodes = 0;
    for _ in 0..runs {
        let created = std::time::Instant::now();
        let mut page = match &chunks {
            Some(chunks) => {
                lingxia_view::ViewSession::new_with_chunks(&source, false, chunks.clone())?
            }
            None => lingxia_view::ViewSession::new(&source)?,
        };
        let create_us = created.elapsed().as_micros() as u64;
        page.enable_eval_phases()?;
        let facts = lingxia_view::platform::DeviceFacts {
            width: (f32::from(width) * scale) as u32,
            height: (f32::from(height) * scale) as u32,
            scale,
            os: "ios".into(),
            locale: std::env::var("LOCALE").unwrap_or_else(|_| "en".into()),
            animation_scale: 1.0,
            ..Default::default()
        };
        let env = facts.environment().ok_or("environment")?.value;
        page.set_environment(serde_json::to_value(env)?)?;
        page.write_state(lingxia_view::session::state::StateWrite::Snapshot {
            rev: 1,
            state: state.clone(),
        })?;
        page.layout(width * scale as u16, height * scale as u16, scale)?;
        let m = page.frame_metrics();
        let p = m.view_phases.unwrap_or_default();
        nodes = m.nodes;
        for (sample, value) in samples.iter_mut().zip([
            create_us,
            m.view_eval_us,
            p.render,
            p.resolve,
            p.encode + p.windows,
            m.layout_us,
            m.total_us,
        ]) {
            sample.push(value);
        }
    }
    println!("{runs} fresh sessions, {nodes} nodes; first frame, ms median:");
    for (name, sample) in names.iter().zip(&mut samples) {
        println!("  {name:<8} {:>8.2}", median(sample));
    }
    Ok(())
}
