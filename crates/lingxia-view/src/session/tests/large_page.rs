use super::*;

// A 4,000-node page laid out from cold, timed: the page's own flow-end scan must not run per node.
#[test]
#[ignore = "measurement: cargo test -p lingxia-view --lib large_page -- --ignored --nocapture"]
fn large_page_layout_cost() {
    let module = source(
        "function render(){return h('page',{},h('scroll',{},...Array.from({length:1000},(_,i)=>h('view',{key:String(i),style:{flexDirection:'row',height:40}},h('text',{},'Row '+i),h('view',{style:{width:8,height:8}}),h('text',{},String(i))))))}",
    );
    let mut page = crate::ViewSession::new(&module).unwrap();
    let started = std::time::Instant::now();
    page.layout(400, 800, 1.0).unwrap();
    println!("4k-node page, first layout: {:?}", started.elapsed());
}

#[test]
fn a_render_that_changes_one_label_of_six_hundred_measures_only_that_label_again() {
    let module = source(
        "function render(){return h('page',{},h('input',{'aria-label':'Search',value:'cats',onChange:()=>{}}),h('text',{},'Status '+globalThis.n),h('scroll',{},...Array.from({length:200},(_,i)=>h('view',{key:String(i),style:{flexDirection:'row',height:40}},h('text',{},'Name '+i),h('text',{},'Kind '+i),h('text',{},String(i*7))))))}",
    );
    let mut page = crate::ViewSession::new(&module).unwrap();
    page.eval("globalThis.n=1").unwrap();
    page.layout(400, 800, 1.0).unwrap();
    page.eval("globalThis.n=2").unwrap();
    page.renderer.texts_measured = 0;
    page.layout(400, 800, 1.0).unwrap();
    assert!(
        page.renderer.texts_measured <= 4,
        "{} texts measured again",
        page.renderer.texts_measured
    );
}

// 600 distinct labels (200 rows of three) under a search field, rendered again with one changed.
#[test]
#[ignore = "measurement: cargo test -p lingxia-view --lib distinct_texts -- --ignored --nocapture"]
fn distinct_texts_relayout_cost() {
    let module = source(
        "function render(){return h('page',{},h('input',{'aria-label':'Search',value:'cats',onChange:()=>{}}),h('text',{},'Status '+globalThis.n),h('scroll',{},...Array.from({length:200},(_,i)=>h('view',{key:String(i),style:{flexDirection:'row',height:40}},h('text',{},'Name '+i),h('text',{},'Kind '+i),h('text',{},String(i*7))))))}",
    );
    let mut page = crate::ViewSession::new(&module).unwrap();
    page.eval("globalThis.n=0").unwrap();
    page.layout(400, 800, 1.0).unwrap();
    let mut samples = Vec::new();
    for n in 1..=21 {
        page.eval(&format!("globalThis.n={n}")).unwrap();
        let started = std::time::Instant::now();
        page.layout(400, 800, 1.0).unwrap();
        let metrics = page.frame_metrics();
        samples.push((
            started.elapsed().as_micros(),
            metrics.layout_us,
            metrics.text_us,
            metrics.view_decode_us,
        ));
    }
    samples.sort();
    let (total, layout, text, _) = samples[samples.len() / 2];
    let mut decode: Vec<u64> = samples.iter().map(|sample| sample.3).collect();
    decode.sort();
    println!(
        "600 texts, one changed, next render (median of 21): total {total} us, layout {layout} us, text {text} us, decode {} us",
        decode[decode.len() / 2]
    );
}

// One spinning element on a 2000-node page: the cost of one animated frame.
#[test]
#[ignore = "measurement: cargo test -p lingxia-view --lib spinner_frame -- --ignored --nocapture"]
fn spinner_frame_cost_on_a_large_page() {
    use crate::session::lifecycle::SurfaceTicket;
    let spin = serde_json::json!({"name":"spin","durationMs":800,"delayMs":0,"iterations":null,"whenReduced":"base","easing":"linear",
      "transforms":[{"kind":"rotate","angle":[{"offset":0,"value":0},{"offset":1,"value":360}]}]});
    let module = source(&format!(
        "function render(){{return h('page',{{}},h('view',{{style:{{width:24,height:24,backgroundColor:'#000000',animation:{spin}}}}}),h('scroll',{{}},...Array.from({{length:666}},(_,i)=>h('view',{{key:String(i),style:{{flexDirection:'row',height:40}}}},h('text',{{}},'Row '+i),h('view',{{style:{{width:8,height:8,backgroundColor:'#ff0000'}}}})))))}}"
    ));
    let mut page = crate::ViewSession::new(&module).unwrap();
    let surface = SurfaceTicket::new(1);
    page.set_animation_surface(Some(surface), std::time::Duration::ZERO)
        .unwrap();
    let offsets = std::collections::HashMap::new();
    let mut frame = |at: std::time::Duration| {
        let started = std::time::Instant::now();
        let nodes = page
            .prepare_view_animated(400, 800, 1.0, at.is_zero(), Some(&offsets), at, |display| {
                Ok(display.nodes.len())
            })
            .unwrap();
        page.animation_presented(surface, page.generation(), at)
            .unwrap();
        (
            started.elapsed().as_micros(),
            page.frame_metrics().compose_us,
            nodes,
        )
    };
    for i in 0..5 {
        frame(std::time::Duration::from_millis(16 * i));
    }
    let mut samples: Vec<_> = (5..45)
        .map(|i| frame(std::time::Duration::from_millis(16 * i)))
        .collect();
    samples.sort();
    let (total, compose, nodes) = samples[samples.len() / 2];
    println!(
        "{nodes}-node page, one spinner, animated frame (median of 40): total {total} us, compose {compose} us"
    );
}

// Twelve 16 KiB textareas in a scroll: the cost of one scroll frame, which renders nothing.
#[test]
#[ignore = "measurement: cargo test -p lingxia-view --lib editor_scroll -- --ignored --nocapture"]
fn editor_scroll_frame_cost() {
    let module = source(
        "function render(){return h('page',{},h('scroll',{},...Array.from({length:12},(_,i)=>h('textarea',{key:String(i),'aria-label':'Notes '+i,value:('line '+i+' of a long note\\n').repeat(700),onChange:()=>{},style:{height:200}}))))}",
    );
    let mut page = crate::ViewSession::new(&module).unwrap();
    let first = page.layout(400, 800, 1.0).unwrap();
    let scroll = first
        .nodes
        .iter()
        .find_map(|node| node.scroll.as_ref())
        .unwrap()
        .id
        .clone();
    let mut samples: Vec<u128> = (0..41)
        .map(|i| {
            let offsets = std::collections::HashMap::from([(scroll.clone(), i as f32 * 10.0)]);
            let started = std::time::Instant::now();
            page.prepare_native(400, 800, 1.0, false, Some(&offsets), |_| Ok(()))
                .unwrap();
            started.elapsed().as_micros()
        })
        .collect();
    samples.sort();
    println!(
        "12 large editors, scroll frame (median of 41): {} us",
        samples[samples.len() / 2]
    );
}

// The CPU fallback painting one 800×800 frame of a 2000-node page.
#[test]
#[ignore = "measurement: cargo test -p lingxia-view --lib cpu_frame -- --ignored --nocapture"]
fn cpu_frame_cost() {
    let module = source(
        "function render(){return h('page',{},h('scroll',{},...Array.from({length:666},(_,i)=>h('view',{key:String(i),style:{flexDirection:'row',height:40}},h('text',{},'Row '+i),h('view',{style:{width:8,height:8,backgroundColor:'#ff0000'}})))))}",
    );
    let mut page = crate::ViewSession::new(&module).unwrap();
    let display = page.layout(800, 800, 1.0).unwrap();
    let mut samples: Vec<u128> = (0..21)
        .map(|_| {
            let display = display.clone();
            let started = std::time::Instant::now();
            display.rasterize().unwrap();
            started.elapsed().as_micros()
        })
        .collect();
    samples.sort();
    println!(
        "800x800 CPU frame (median of 21): {} us",
        samples[samples.len() / 2]
    );
}

// A text-heavy page relaid out: 1500 wrapped labels, some 6000 glyph runs.
#[test]
#[ignore = "measurement: cargo test -p lingxia-view --lib many_runs -- --ignored --nocapture"]
fn many_runs_relayout_cost() {
    let module = source(
        "function render(){return h('page',{},h('text',{},'Status '+globalThis.n),h('scroll',{},...Array.from({length:1500},(_,i)=>h('text',{key:String(i),style:{width:60}},'Line one '+i+' line two line three'))))}",
    );
    let mut page = crate::ViewSession::new(&module).unwrap();
    page.eval("globalThis.n=0").unwrap();
    page.layout(400, 800, 1.0).unwrap();
    let mut samples = Vec::new();
    let mut decode = Vec::new();
    for n in 1..=11 {
        page.eval(&format!("globalThis.n={n}")).unwrap();
        let started = std::time::Instant::now();
        page.layout(400, 800, 1.0).unwrap();
        samples.push(started.elapsed().as_micros());
        decode.push(page.frame_metrics().view_decode_us);
    }
    samples.sort();
    decode.sort();
    println!(
        "1500 wrapped labels, next render (median of 11): {} us, decode {} us, {} ink boxes kept",
        samples[samples.len() / 2],
        decode[decode.len() / 2],
        page.renderer.ink_cache.len()
    );
}

// 300 fields sized in `ch` and 100 date fields, relaid out.
#[test]
#[ignore = "measurement: cargo test -p lingxia-view --lib ch_fields -- --ignored --nocapture"]
fn ch_fields_relayout_cost() {
    let module = source(
        "function render(){return h('page',{},h('text',{},'Status '+globalThis.n),h('scroll',{},...Array.from({length:300},(_,i)=>h('view',{key:'c'+i,style:{width:(4+i%8)+'ch',height:10}})),...Array.from({length:100},(_,i)=>h('input',{key:'d'+i,type:'date','aria-label':'Day '+i,value:'2026-12-04',onChange:()=>{}}))))}",
    );
    let mut page = crate::ViewSession::new(&module).unwrap();
    page.eval("globalThis.n=0").unwrap();
    page.layout(400, 800, 1.0).unwrap();
    let mut samples = Vec::new();
    for n in 1..=11 {
        page.eval(&format!("globalThis.n={n}")).unwrap();
        page.layout(400, 800, 1.0).unwrap();
        samples.push(page.frame_metrics().layout_us);
    }
    samples.sort();
    println!(
        "300 ch boxes and 100 date fields, next render layout (median of 11): {} us",
        samples[samples.len() / 2]
    );
}
