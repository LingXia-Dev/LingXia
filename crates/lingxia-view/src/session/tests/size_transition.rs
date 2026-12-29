//! `transition-size` on a fake 60 Hz clock: a resized box paints from the size it had to the
//! size layout gives it, clipping its children at the size reached.
use crate::session::lifecycle::SurfaceTicket;
use crate::{DisplayList, ViewSession, animation::Wakeup};
use std::time::Duration;

const SURFACE: SurfaceTicket = SurfaceTicket::new(1);

fn frame_time(index: u64) -> Duration {
    Duration::from_micros(index * 16_667)
}

/// A red panel 100 wide, 20 high closed and 80 open, holding a blue block 50 wide and always
/// 80 high; a green row follows it, with `extra` in its style.
fn page(extra: &str) -> ViewSession {
    let module = super::source(&format!(
        "function render(){{const open=useLocal(false);const motion=p=>({{properties:[p],durationMs:200,delayMs:0,easing:'linear'}});return h('page',{{style:{{backgroundColor:'#ffffff'}}}},h('button',{{'data-testid':'toggle',onClick(){{open.set(!open.value)}},style:{{position:'absolute',left:150,top:0,width:40,height:10}}}},'T'),h('view',{{'data-testid':'panel',style:{{width:100,height:open.value?80:20,overflow:'hidden',backgroundColor:'#ff0000',transition:motion('size')}}}},h('view',{{style:{{width:50,height:80,minHeight:80,backgroundColor:'#0000ff'}}}})),h('view',{{'data-testid':'after',style:{{width:100,height:10,backgroundColor:'#00ff00'{extra}}}}}))}}"
    ));
    let mut page = ViewSession::new(&module).unwrap();
    page.set_animation_surface(Some(SURFACE), Duration::ZERO)
        .unwrap();
    page
}

struct Shot {
    nodes: Vec<crate::scene::node::NodeSnapshot>,
    pixels: Vec<u8>,
}

fn present(page: &mut ViewSession, at: Duration, rebuild: bool) -> (Shot, Wakeup) {
    let shot = page
        .prepare_view_animated(200, 100, 1.0, rebuild, None, at, |display: DisplayList| {
            Ok(Shot {
                nodes: display.nodes.to_vec(),
                pixels: display
                    .rasterize()
                    .unwrap()
                    .pixels
                    .data_as_u8_slice()
                    .to_vec(),
            })
        })
        .unwrap();
    assert!(
        page.animation_presented(SURFACE, page.generation(), at)
            .unwrap()
    );
    (shot, page.view_animation_wakeup(at).unwrap())
}

/// How many rows of column `x` are mostly `channel` (0 red, 1 green, 2 blue).
fn rows(shot: &Shot, x: usize, channel: usize) -> usize {
    (0..100)
        .filter(|y| {
            let at = (y * 200 + x) * 4;
            (0..3).all(|c| {
                if c == channel {
                    shot.pixels[at + c] > 200
                } else {
                    shot.pixels[at + c] < 60
                }
            })
        })
        .count()
}

fn toggle(page: &mut ViewSession, shot: &Shot) {
    let handle = shot
        .nodes
        .iter()
        .find(|n| n.test_id == "toggle")
        .unwrap()
        .on_click
        .unwrap();
    assert!(page.click(page.generation(), handle).unwrap());
}

fn height(shot: &Shot, id: &str) -> f32 {
    shot.nodes.iter().find(|n| n.test_id == id).unwrap().bounds[3]
}

/// Each frame's painted panel height (red at x = 75) and shown child height (blue at x = 25).
fn run(page: &mut ViewSession, from: u64) -> (Vec<(usize, usize)>, Shot) {
    let mut frames = Vec::new();
    for index in from..from + 40 {
        let (shot, wakeup) = present(page, frame_time(index), index == from);
        frames.push((rows(&shot, 75, 0), rows(&shot, 25, 2)));
        if wakeup == Wakeup::None {
            return (frames, shot);
        }
    }
    panic!("the transition never ends: {frames:?}");
}

#[test]
fn a_box_grows_and_shrinks_through_the_sizes_between_and_clips_its_children_there() {
    let mut page = page("");
    let (shot, _) = present(&mut page, frame_time(0), true);
    assert_eq!((rows(&shot, 75, 0), rows(&shot, 25, 2)), (20, 20));
    toggle(&mut page, &shot);
    let (frames, shot) = run(&mut page, 1);
    let opening = frames.len() as u64;
    assert_eq!(frames[0], (20, 20), "the first frame shows the old size");
    assert_eq!(*frames.last().unwrap(), (80, 80));
    assert_eq!(height(&shot, "panel"), 80.0);
    assert!(frames.windows(2).all(|w| w[0].0 <= w[1].0), "{frames:?}");
    assert!(
        frames.iter().filter(|f| f.0 > 22 && f.0 < 78).count() >= 8,
        "{frames:?}"
    );
    assert!(
        frames.iter().all(|(panel, child)| panel == child),
        "the child shows as far as the panel has got: {frames:?}"
    );
    assert_eq!(page.frame_metrics().layout_motions, 0);
    // A frame after the open one has settled, as a later tap would find the page.
    let (shot, _) = present(&mut page, frame_time(1 + opening), false);
    toggle(&mut page, &shot);
    let (frames, shot) = run(&mut page, 2 + opening);
    // A transition that follows a finished one starts up to two frames in, whatever it animates.
    assert!(
        frames[0].0 >= 68 && frames[0].0 == frames[0].1,
        "it closes from the open size: {frames:?}"
    );
    assert_eq!(*frames.last().unwrap(), (20, 20));
    assert_eq!(height(&shot, "panel"), 20.0);
    assert!(frames.windows(2).all(|w| w[0].0 >= w[1].0), "{frames:?}");
    assert!(
        frames.iter().filter(|f| f.0 > 22 && f.0 < 78).count() >= 8,
        "{frames:?}"
    );
    assert!(
        frames.iter().all(|(panel, child)| panel == child),
        "{frames:?}"
    );
}

#[test]
fn a_box_that_closes_to_nothing_closes_all_the_way() {
    let module = super::source(
        "function render(){const open=useLocal(true);return h('page',{style:{backgroundColor:'#ffffff'}},h('button',{'data-testid':'toggle',onClick(){open.set(false)},style:{position:'absolute',left:150,top:0,width:40,height:10}},'T'),h('view',{'data-testid':'panel',style:{width:100,height:open.value?80:0,overflow:'hidden',backgroundColor:'#ff0000',transition:{properties:['size'],durationMs:200,delayMs:0,easing:'linear'}}}))}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    page.set_animation_surface(Some(SURFACE), Duration::ZERO)
        .unwrap();
    let (shot, _) = present(&mut page, frame_time(0), true);
    assert_eq!(rows(&shot, 75, 0), 80);
    toggle(&mut page, &shot);
    // Nothing else moves, and layout gives it no size from the first frame on.
    let (frames, _) = run(&mut page, 1);
    assert_eq!(frames[0].0, 80, "the first frame shows the old size");
    assert_eq!(frames.last().unwrap().0, 0, "{frames:?}");
}

#[test]
fn layout_takes_the_new_size_at_once_and_a_follower_with_layout_motion_keeps_to_the_edge() {
    let mut page =
        page(",transition:{properties:['layout'],durationMs:200,delayMs:0,easing:'linear'}");
    let (mut shot, _) = present(&mut page, frame_time(0), true);
    let mut index = 0;
    for (laid_out, lands) in [(80.0, 80), (20.0, 20)] {
        toggle(&mut page, &shot);
        let first = index + 1;
        loop {
            index += 1;
            assert!(index < first + 40, "the transition never ends");
            let (next, wakeup) = present(&mut page, frame_time(index), index == first);
            shot = next;
            assert_eq!(height(&shot, "panel"), laid_out, "layout does not animate");
            let panel = rows(&shot, 75, 0);
            // The green row sits right under the red panel's painted edge on every frame.
            let green = (0..100).find(|y| {
                let at = (y * 200 + 75) * 4;
                shot.pixels[at + 1] > 200 && shot.pixels[at] < 60 && shot.pixels[at + 2] < 60
            });
            assert!(
                green.is_some_and(|top| top.abs_diff(panel) <= 1),
                "frame {index}: panel {panel}, follower {green:?}"
            );
            if wakeup == Wakeup::None {
                assert_eq!(panel, lands);
                break;
            }
        }
    }
}

#[test]
fn reversing_mid_flight_continues_from_the_size_on_screen() {
    let mut page = page("");
    let (shot, _) = present(&mut page, frame_time(0), true);
    toggle(&mut page, &shot);
    let mut last = 20;
    let mut shot = shot;
    for index in 1..7 {
        shot = present(&mut page, frame_time(index), index == 1).0;
        last = rows(&shot, 75, 0);
    }
    assert!(last > 30 && last < 70, "{last}");
    toggle(&mut page, &shot);
    let (frames, _) = run(&mut page, 7);
    assert!(
        frames[0].0.abs_diff(last) <= 6,
        "no jump: {last} then {frames:?}"
    );
    assert!(frames.windows(2).all(|w| w[0].0 >= w[1].0), "{frames:?}");
    assert_eq!(frames.last().unwrap().0, 20);
}

#[test]
fn glass_id_links_sibling_geometry_without_carrying_the_old_action() {
    let module = super::source(
        "function render(){const open=useLocal(false);return h('page',{},open.value?h('view',{glassId:'player',style:{glass:'regular',width:160,height:80,borderRadius:12}}):h('button',{glassId:'player',onClick(){open.set(true)},style:{glass:'regular',width:44,height:44,borderRadius:22}},'Play'))}",
    );
    check_linked_glass(&module, [12.0; 4]);
}

#[test]
fn grouped_glass_tracks_individual_corners() {
    let module = super::source(
        "function render(){const open=useLocal(false);return h('page',{},h('view',{style:{glassMerge:4}},open.value?h('view',{glassId:'player',style:{glass:'regular',width:160,height:80,borderRadius:12,borderTopRightRadius:4}}):h('button',{glassId:'player',onClick(){open.set(true)},style:{glass:'regular',width:44,height:44,borderRadius:22}},'Play')))}",
    );
    check_linked_glass(&module, [12.0, 4.0, 12.0, 12.0]);
}

fn check_linked_glass(module: &str, radii: [f32; 4]) {
    use crate::scene::composite::{Layer, Step};
    let mut page = ViewSession::new(module).unwrap();
    page.set_animation_surface(Some(SURFACE), Duration::ZERO)
        .unwrap();
    let frame = |page: &mut ViewSession, ms, rebuild| {
        let at = Duration::from_millis(ms);
        let frame = page
            .prepare_view_animated(200, 100, 1.0, rebuild, None, at, Ok)
            .unwrap();
        assert!(
            page.animation_presented(SURFACE, page.generation(), at)
                .unwrap()
        );
        let plan = frame.composition_plan().unwrap();
        let shape = plan
            .steps()
            .iter()
            .find_map(|step| match step {
                Step::Push(Layer::LiquidGlass { shapes, .. }) => Some(shapes[0]),
                _ => None,
            })
            .unwrap();
        (shape, frame.nodes.iter().find_map(|n| n.on_click))
    };
    let (closed, play) = frame(&mut page, 0, true);
    assert!(page.click(page.generation(), play.unwrap()).unwrap());
    let (start, action) = frame(&mut page, 16, true);
    assert_eq!(start, closed);
    assert_eq!(action, None);
    let (middle, _) = frame(&mut page, 116, false);
    assert!(middle.bounds[2] > 44.0 && middle.bounds[2] < 160.0);
    assert!(middle.radii[0] > 12.0 && middle.radii[0] < 22.0);
    let (end, _) = frame(&mut page, 1016, false);
    assert_eq!(end.bounds[2..], [160.0, 80.0]);
    assert_eq!(end.radii, radii);
    if radii[0] != radii[1] {
        assert!(middle.radii[1] < middle.radii[0]);
    }
}

#[test]
fn duplicate_glass_owners_explain_how_to_fix_the_link() {
    let module = super::source(
        "function render(){return h('page',{},h('view',{glassId:'player','data-testid':'mini'}),h('view',{glassId:'player','data-testid':'expanded'}))}",
    );
    let mut page = ViewSession::new(&module).unwrap();
    let error = page.layout(200, 100, 1.0).err().unwrap();
    assert!(error.contains("glassId") && error.contains("player"));
    assert!(
        error.contains("mini") && error.contains("expanded"),
        "{error}"
    );
}

#[test]
fn a_glass_menu_expands_from_its_invoker_above_and_below() {
    use crate::scene::composite::{Layer, Step};
    for top in [0, 160] {
        let module = super::source(
            "function render(){const open=useLocal(false);return h('page',{},h('button',{id:'invoker',onClick(){open.set(!open.value)},style:{position:'absolute',left:20,top:TOP,width:40,height:40,borderRadius:20}},'Open'),h('popover',{id:'actions',anchor:'invoker',open:open.value,onOpenChange(){},role:'menu','aria-label':'Actions',className:'starting:grow exit:shrink',style:{glass:'regular',width:120,height:80,borderRadius:8,transition:{properties:['transform'],durationMs:200,delayMs:0,easing:'linear'}}}))}"
        ).replace("TOP", &top.to_string()).replace("__lingxiaPublish(render);", "configureClasses([{name:'starting:grow',when:{state:'starting'},style:{scale:0.5}},{name:'exit:shrink',when:{state:'exit'},style:{scale:0.5}}]);__lingxiaPublish(render);");
        let mut page = ViewSession::new(&module).unwrap();
        page.set_animation_surface(Some(SURFACE), Duration::ZERO)
            .unwrap();
        let frame = |page: &mut ViewSession, ms, rebuild| {
            let at = Duration::from_millis(ms);
            let display = page
                .prepare_view_animated(240, 200, 1.0, rebuild, None, at, Ok)
                .unwrap();
            page.animation_presented(SURFACE, page.generation(), at)
                .unwrap();
            display
        };
        let closed = frame(&mut page, 0, true);
        let open = closed.nodes.iter().find_map(|n| n.on_click).unwrap();
        assert!(page.click(page.generation(), open).unwrap());
        let bounds = |page: &mut ViewSession, ms, rebuild| {
            let plan = frame(page, ms, rebuild).composition_plan().unwrap();
            plan.steps()
                .iter()
                .find_map(|s| match s {
                    Step::Push(Layer::LiquidGlass { shapes, .. }) => {
                        Some((shapes[0].bounds, shapes[0].radii))
                    }
                    _ => None,
                })
                .unwrap()
        };
        let (start, first) = bounds(&mut page, 16, true);
        let (end, last) = bounds(&mut page, 316, false);
        let settled = frame(&mut page, 332, false);
        let close = settled.nodes.iter().find_map(|n| n.on_click).unwrap();
        assert!(page.click(page.generation(), close).unwrap());
        let (leaving, exit) = bounds(&mut page, 348, true);
        assert_eq!(leaving, end);
        let (midway, middle) = bounds(&mut page, 448, false);
        assert_eq!(first, [20.0; 4]);
        assert_eq!(last, [8.0; 4]);
        assert_eq!(exit, last);
        assert_eq!(middle, [14.0; 4]);
        for i in 0..4 {
            assert!(
                (midway[i] - (start[i] + end[i]) * 0.5).abs() < 0.1,
                "{midway:?} {start:?} {end:?}"
            );
        }
        assert_eq!(start[2], end[2] * 0.5);
        assert_eq!(start[0], (40.0 + end[0]) * 0.5);
        assert_eq!(start[1], (top as f32 + 20.0 + end[1]) * 0.5);
    }
}
