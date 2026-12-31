//! A `drag` element that came to rest hears the page's answer only from a frame rendered after
//! the page heard it settle.
use super::*;

const STEP: Duration = Duration::from_millis(16);

fn page(platform: &Platform, worker: &Arc<ViewWorker>, snap: &str, still: bool) -> ViewHost<Fake> {
    let host = platform.host(
        worker,
        &source(&format!(
            "function render(){{const at=useLocal(0);return h('page',{{}},h('view',{{drag:'x',dragSnapPoints:[0,50],{snap},'aria-label':'Card',style:{{width:40,height:40,backgroundColor:'#ff0000'}}}}),h('text',{{}},'at '+at.value))}}"
        )),
        false,
    );
    if still {
        let mut environment = host.adapter().environment.lock().unwrap();
        environment.as_mut().unwrap().value.reduced_motion = Some(true);
    }
    host.set_visible(true);
    platform.settle(&[&host]);
    assert_eq!(host.failure().map(|failure| failure.error), None);
    host
}

fn finger(host: &ViewHost<Fake>, phase: PointerPhase, x: f32) {
    host.pointer(Pointer {
        phase,
        x,
        y: 20.0,
        slop: 8.0,
        velocity: [0.0; 2],
        min_fling: 50.0,
        ..Default::default()
    });
}

/// The card's left edge in every frame built from the `from`th on.
fn edges(host: &ViewHost<Fake>, from: usize) -> Vec<f32> {
    let log = host.adapter().log.lock().unwrap();
    log.rect_history[from..]
        .iter()
        .flatten()
        .filter(|(color, _)| *color == [255, 0, 0, 255])
        .map(|(_, bounds)| bounds[0])
        .collect()
}

/// Runs `ask`, whose frame then stays in the build while `meanwhile` runs. Returns how many
/// frames are built once that one is.
fn while_building(host: &ViewHost<Fake>, ask: impl FnOnce(), meanwhile: impl FnOnce()) -> usize {
    let (began, wait) = channel();
    let (go, held) = channel();
    *host.adapter().build_gate.lock().unwrap() = Some((began, held));
    ask();
    wait.recv_timeout(Duration::from_secs(30)).unwrap();
    meanwhile();
    let built = host.adapter().log.lock().unwrap().rect_history.len() + 1;
    go.send(()).unwrap();
    built
}

#[test]
fn a_pen_ends_the_fingers_drag_at_its_previous_point() {
    let worker = ViewWorker::spawn("test-pen-drag").unwrap();
    let platform = Platform::new(&[&worker]);
    let host = page(
        &platform,
        &worker,
        "snapIndex:1,onSnapIndexChange(){at.set('changed')},onDragStart(){at.set('start')},onDragEnd(e){at.set(at.value+' '+e.index+' '+e.velocity)}",
        false,
    );
    finger(&host, PointerPhase::Down, 120.0);
    finger(&host, PointerPhase::Move, 20.0);
    platform.settle(&[&host]);
    assert_eq!(last(&host), ["at start"]);
    host.pointer(Pointer {
        id: 2,
        kind: crate::interaction::view::PointerKind::Pen,
        x: 160.0,
        y: 200.0,
        ..Default::default()
    });
    finger(&host, PointerPhase::Up, 20.0);
    run_frames(&platform, &host, 90);
    assert_eq!(last(&host), ["at start 1 0"]);
    assert_eq!(edges(&host, 0).last(), Some(&50.0));
}

#[test]
fn a_card_that_comes_to_rest_while_a_frame_builds_stays_there() {
    let mut moved = Vec::new();
    for still in [false, true] {
        let worker = ViewWorker::spawn("test-drag-settle").unwrap();
        let platform = Platform::new(&[&worker]);
        let host = page(&platform, &worker, "snapBind:at", still);
        finger(&host, PointerPhase::Down, 20.0);
        finger(&host, PointerPhase::Move, 60.0);
        platform.settle(&[&host]);
        let landed = if still {
            // The release lands the card at once.
            while_building(
                &host,
                || finger(&host, PointerPhase::Move, 110.0),
                || finger(&host, PointerPhase::Up, 110.0),
            )
        } else {
            finger(&host, PointerPhase::Move, 110.0);
            finger(&host, PointerPhase::Up, 110.0);
            platform.settle(&[&host]);
            while_building(
                &host,
                || {
                    platform.advance_clocked(&[&host], STEP);
                },
                || {
                    platform.advance_clocked(&[&host], Duration::from_secs(2));
                },
            )
        };
        run_frames(&platform, &host, 90);
        let edges = edges(&host, landed);
        moved.push((still, last(&host), edges));
    }
    // Each edge of the card from then on: its point, and nothing else.
    moved.retain(|(_, text, edges)| {
        *text != ["at 1"] || edges.is_empty() || edges.iter().any(|x| (x - 50.0).abs() > 0.5)
    });
    assert!(moved.is_empty(), "(reduced motion, text, edges): {moved:?}");
}

#[test]
fn a_card_whose_page_keeps_its_point_springs_back() {
    // A page that says no, and one that does not listen.
    for snap in ["snapIndex:0,onSnapIndexChange(){}", "onDragEnd(){}"] {
        for still in [false, true] {
            let worker = ViewWorker::spawn("test-drag-refused").unwrap();
            let platform = Platform::new(&[&worker]);
            let host = page(&platform, &worker, snap, still);
            finger(&host, PointerPhase::Down, 20.0);
            finger(&host, PointerPhase::Move, 60.0);
            finger(&host, PointerPhase::Move, 110.0);
            platform.settle(&[&host]);
            finger(&host, PointerPhase::Up, 110.0);
            run_frames(&platform, &host, 120);
            let edges = edges(&host, 0);
            assert!(edges.iter().any(|x| *x > 40.0), "{snap} {still}: {edges:?}");
            assert_eq!(edges.last(), Some(&0.0), "{snap} {still}: {edges:?}");
        }
    }
}
