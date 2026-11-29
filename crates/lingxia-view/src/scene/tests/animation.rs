use super::*;
use crate::animation::{Visual, interpolate::Transform};
use std::collections::BTreeMap;

#[test]
fn subtree_translation_recovers_offscreen_paint_without_moving_siblings() {
    let mut page = crate::ViewSession::new(&crate::session::tests::source(
        "function render(){return h('view',{style:{display:'grid',width:100,height:100}},h('view',{'data-testid':'card',style:{gridColumn:'1',gridRow:'1',left:120,top:10,width:30,height:30,backgroundColor:'#ff0000'}}),h('view',{'data-testid':'sibling',style:{gridColumn:'1',gridRow:'1',left:0,top:50,width:20,height:20,backgroundColor:'#00ff00'}}));}"
    )).unwrap();
    let original = page.layout(100, 100, 1.0).unwrap();
    let card = original.nodes.iter().find(|n| n.test_id == "card").unwrap();
    assert_eq!(card.visible_bounds[2], 0.0);
    let visuals = BTreeMap::from([(
        card.identity.clone(),
        Visual {
            opacity: None,
            transforms: vec![Transform::Translate([-100.0, 0.0])],
            ..Default::default()
        },
    )]);
    let display = original
        .retained
        .compose_animated(&HashMap::new(), &visuals)
        .unwrap();
    assert_eq!(display.nodes[1].bounds, [20.0, 10.0, 30.0, 30.0]);
    assert_eq!(display.nodes[1].visible_bounds, display.nodes[1].bounds);
    assert_eq!(display.nodes[2].bounds, original.nodes[2].bounds);
    let frame = display.rasterize().unwrap();
    let pixel = |x: usize, y: usize| {
        &frame.pixels.data_as_u8_slice()[(y * 100 + x) * 4..(y * 100 + x) * 4 + 4]
    };
    assert_eq!(pixel(25, 15), [255, 0, 0, 255]);
    assert_eq!(pixel(5, 55), [0, 255, 0, 255]);
}

#[test]
fn transformed_plot_selection_uses_original_geometry_inside_static_scroll_clips() {
    for kind in ["bar", "pie"] {
        let source = format!(
            "function render(){{return h('scroll',{{style:{{width:100,height:80,borderRadius:8}}}},h('view',{{'data-testid':'card',style:{{width:80,height:140}}}},h('plot',{{kind:'{kind}',values:[2,4,6],colors:['#123456'],'aria-label':'Series',onSelect:()=>{{}},style:{{width:80,height:60}}}})));}}"
        );
        let mut page = crate::ViewSession::new(&crate::session::tests::source(&source)).unwrap();
        let original = page.layout(100, 100, 1.0).unwrap();
        let scroll = original.nodes[0].scroll.as_ref().unwrap().id.clone();
        let offsets = HashMap::from([(scroll, 10.0)]);
        let original = original.retained.compose(&offsets).unwrap();
        let owner = &original.nodes[1];
        let visual = Visual {
            opacity: Some(0.5),
            transforms: vec![
                Transform::Translate([4.0, -10.0]),
                Transform::Scale([0.7, 0.6]),
            ],
            ..Default::default()
        };
        let [x, y, w, h] = owner.bounds.map(f64::from);
        let matrix = visual.matrix([x + w / 2.0, y + h / 2.0]).unwrap();
        let display = original
            .retained
            .compose_animated(
                &offsets,
                &BTreeMap::from([(owner.identity.clone(), visual)]),
            )
            .unwrap();
        let plot = &display.nodes[2];
        assert_eq!(plot.clips, original.nodes[2].clips);
        let original_plot = original.nodes[2].plot.as_ref().unwrap();
        for x in 5..75 {
            for y in 5..45 {
                // Stay away from exact bin edges: the host supplies f32 points.
                let point = [x as f32 + 0.37, y as f32 + 0.29];
                let mapped =
                    matrix * vello_cpu::kurbo::Point::new(point[0] as f64, point[1] as f64);
                let mapped = [mapped.x as f32, mapped.y as f32];
                if plot.clips.iter().all(|clip| clip.contains(mapped)) {
                    assert_eq!(
                        plot.hit_test_plot(mapped),
                        original_plot.hit_test(original.nodes[2].bounds, point),
                        "kind={kind} point={point:?}"
                    );
                }
            }
        }
        assert!(plot.hit_test_plot([-1.0, 20.0]).is_none());
    }
}

#[test]
fn animated_opacity_replaces_base_alpha_and_isolates_overlapping_children() {
    let mut page = crate::ViewSession::new(&crate::session::tests::source(
        "function render(){return h('view',{style:{display:'grid',width:40,height:40,opacity:0.8}},h('view',{style:{gridColumn:'1',gridRow:'1',width:40,height:40,backgroundColor:'#ff0000'}}),h('view',{style:{gridColumn:'1',gridRow:'1',width:40,height:40,backgroundColor:'#0000ff'}}));}"
    )).unwrap();
    let display = page.layout(50, 50, 1.0).unwrap().animate_for_test(
        0,
        Visual {
            opacity: Some(0.5),
            transforms: vec![],
            ..Default::default()
        },
    );
    let frame = display.rasterize().unwrap();
    let pixel = &frame.pixels.data_as_u8_slice()[(10 * 50 + 10) * 4..(10 * 50 + 10) * 4 + 4];
    for (actual, expected) in pixel.iter().zip([123u8, 124, 253, 255]) {
        assert!(actual.abs_diff(expected) <= 1);
    }
}

#[test]
fn animated_interactive_geometry_is_rejected_before_build_when_unsupported() {
    for tag in ["input", "scroll", "slider"] {
        let label = if tag == "slider" {
            "'aria-label':'Control',"
        } else {
            ""
        };
        let source = format!(
            "function render(){{return h('view',{{}},h('{tag}',{{{label}style:{{width:50,height:30}}}}));}}"
        );
        let mut page = crate::ViewSession::new(&crate::session::tests::source(&source)).unwrap();
        let display = page.layout(100, 100, 1.0).unwrap();
        let visuals = BTreeMap::from([(
            display.nodes[0].identity.clone(),
            Visual {
                opacity: None,
                transforms: vec![Transform::Scale([0.9, 0.9])],
                ..Default::default()
            },
        )]);
        assert!(
            display
                .retained
                .compose_animated(&HashMap::new(), &visuals)
                .is_err(),
            "{tag}"
        );
    }
}

fn primitives(scale: f32) -> DisplayList {
    let mut page = crate::ViewSession::new(&crate::session::tests::source(
        "function render(){return h('view',{});}",
    ))
    .unwrap();
    let mut display = page.layout(80, 80, scale).unwrap();
    display.commands = vec![
        Paint::Transform(Affine::new([2.0, 0.0, 0.0, 1.5, 8.0, 6.0])),
        Paint::Clip(ClipSnapshot {
            bounds: [0.0, 0.0, 16.0, 16.0],
            radius: 0.0,
            radii: None,
            transform: None,
        }),
        Paint::Opacity {
            node: 0,
            alpha: 0.5,
        },
        Paint::Rect {
            color: [255, 0, 0, 255],
            bounds: [0.0, 0.0, 8.0, 8.0],
            radius: 0.0,
            corners: None,
        },
        Paint::PopOpacity,
        Paint::PopClip,
        Paint::Transform(Affine::IDENTITY),
        Paint::Rect {
            color: [0, 255, 0, 255],
            bounds: [0.0, 0.0, 4.0, 4.0],
            radius: 0.0,
            corners: None,
        },
    ];
    display
}

#[test]
fn transformed_primitives_have_expected_pixels_and_reset_for_siblings() {
    for scale in [1.0, 2.0] {
        let frame = primitives(scale).rasterize().unwrap();
        let pixel = |x: usize, y: usize| {
            let i = ((y as f32 * scale) as usize * 80 + (x as f32 * scale) as usize) * 4;
            &frame.pixels.data_as_u8_slice()[i..i + 4]
        };
        assert_eq!(pixel(1, 1), [0, 255, 0, 255]);
        assert_eq!(pixel(6, 6), [246, 247, 251, 255]);
        let red = pixel(22, 16);
        assert!(red[0] > 245 && (120..130).contains(&red[1]) && (120..130).contains(&red[2]));
        assert_eq!(pixel(25, 19), [246, 247, 251, 255]);
        let composed = primitives(scale).rasterize_composited().unwrap();
        for (a, b) in frame
            .pixels
            .data_as_u8_slice()
            .iter()
            .zip(composed.pixels.data_as_u8_slice())
        {
            assert!(a.abs_diff(*b) <= 2);
        }
    }
}

#[test]
fn unsupported_transforms_fail_in_both_paint_paths() {
    // Rotations and mirrors paint; singular and unbounded matrices never do.
    for matrix in [Affine::scale(-1.0), Affine::rotate(0.1)] {
        let mut display = primitives(1.0);
        display.commands[0] = Paint::Transform(matrix);
        assert!(display.rasterize().is_ok());
        let mut display = primitives(1.0);
        display.commands[0] = Paint::Transform(matrix);
        assert!(display.rasterize_composited().is_ok());
    }
    for matrix in [
        Affine::scale(0.0),
        Affine::translate((f64::NAN, 0.0)),
        Affine::translate((1e13, 0.0)),
    ] {
        let mut display = primitives(1.0);
        display.commands[0] = Paint::Transform(matrix);
        assert!(display.rasterize().is_err());
        let mut display = primitives(1.0);
        display.commands[0] = Paint::Transform(matrix);
        assert!(display.rasterize_composited().is_err());
    }
}

#[test]
fn backdrop_clip_and_blur_follow_uniform_scale_and_reject_nonuniform_scale() {
    let mut display = primitives(2.0);
    display.commands = vec![
        Paint::Transform(Affine::new([0.5, 0.0, 0.0, 0.5, 8.0, 6.0])),
        Paint::Backdrop {
            node: 0,
            clip: ClipSnapshot {
                bounds: [0.0, 0.0, 16.0, 16.0],
                radius: 2.0,
                radii: None,
                transform: None,
            },
            blur: 4.0,
            saturation: 1.0,
            opacity: 1.0,
            brightness_clamp: None,
        },
        Paint::PopBackdrop,
    ];
    let plan = display.composition_plan().unwrap();
    let backdrop = plan
        .steps()
        .iter()
        .find_map(|step| match step {
            crate::scene::composite::Step::Push(crate::scene::composite::Layer::Backdrop {
                clip,
                blur,
                ..
            }) => Some((clip, blur)),
            _ => None,
        })
        .unwrap();
    assert_eq!(backdrop.0.bounds, [16.0, 12.0, 16.0, 16.0]);
    assert_eq!(backdrop.0.radius, 2.0);
    assert_eq!(*backdrop.1, 4.0);
    display.commands[0] = Paint::Transform(Affine::scale_non_uniform(0.5, 0.6));
    assert!(display.composition_plan().is_err());
}

#[test]
fn groups_with_no_surface_inside_draw_in_their_span_and_a_frame_clip_is_dropped() {
    use crate::scene::composite::{Layer, Step};
    let clip = |bounds| ClipSnapshot {
        bounds,
        radius: 0.0,
        radii: None,
        transform: None,
    };
    let rect = Paint::Rect {
        color: [255, 0, 0, 255],
        bounds: [0.0, 0.0, 8.0, 8.0],
        radius: 0.0,
        corners: None,
    };
    let mut display = primitives(1.0);
    display.commands = vec![
        Paint::Clip(clip([4.0, 4.0, 20.0, 20.0])),
        Paint::Opacity {
            node: 0,
            alpha: 0.5,
        },
        rect.clone(),
        Paint::PopOpacity,
        Paint::PopClip,
    ];
    let plan = display.composition_plan().unwrap();
    assert!(
        plan.steps()
            .iter()
            .all(|step| matches!(step, Step::Draw(_))),
        "a clip and an opacity group around plain paints need no surface"
    );
    display.commands = vec![
        Paint::Clip(clip([0.0, 0.0, 80.0, 80.0])),
        Paint::Clip(clip([4.0, 4.0, 20.0, 20.0])),
        Paint::Backdrop {
            node: 0,
            clip: clip([4.0, 4.0, 16.0, 16.0]),
            blur: 4.0,
            saturation: 1.0,
            opacity: 1.0,
            brightness_clamp: None,
        },
        rect,
        Paint::PopBackdrop,
        Paint::PopClip,
        Paint::PopClip,
    ];
    let plan = display.composition_plan().unwrap();
    let groups: Vec<_> = plan
        .steps()
        .iter()
        .filter_map(|step| match step {
            Step::Push(Layer::Clip(clip)) => Some(format!("clip {:?}", clip.bounds)),
            Step::Push(Layer::Backdrop { .. }) => Some("backdrop".into()),
            Step::Push(_) => Some("other".into()),
            _ => None,
        })
        .collect();
    assert_eq!(groups, ["clip [4.0, 4.0, 20.0, 20.0]", "backdrop"]);
}

#[test]
fn group_surfaces_cover_what_they_paint_and_the_backdrop_they_read() {
    let rect = |bounds| Paint::Rect {
        color: [255, 0, 0, 255],
        bounds,
        radius: 0.0,
        corners: None,
    };
    let clip = ClipSnapshot {
        bounds: [40.0, 40.0, 20.0, 20.0],
        radius: 0.0,
        radii: None,
        transform: None,
    };
    let mut display = primitives(1.0);
    display.commands = vec![
        Paint::Blur {
            node: 0,
            radius: 2.0,
        },
        rect([10.0, 10.0, 8.0, 8.0]),
        Paint::PopBlur,
        Paint::Backdrop {
            node: 1,
            clip,
            blur: 4.0,
            saturation: 1.0,
            opacity: 1.0,
            brightness_clamp: None,
        },
        rect([42.0, 42.0, 4.0, 4.0]),
        Paint::PopBackdrop,
    ];
    let plan = display.composition_plan().unwrap();
    // The blurred square plus its 3-sigma spread and a 2 px fringe.
    assert_eq!(plan.extents()[0], [0, 0, 28, 28]);
    let [x0, y0, x1, y1] = plan.extents()[1];
    assert!(
        x0 <= 40 && y0 <= 40 && x1 >= 60 && y1 >= 60,
        "holds the glass"
    );
    assert!((x1 - x0) < 80 && (y1 - y0) < 80, "not the whole frame");
}

#[test]
fn a_morphing_vector_paints_the_sampled_geometry_with_its_own_fill() {
    use crate::animation::transition::Overrides;
    let mut page = crate::ViewSession::new(&crate::session::tests::source(
        "function render(){return h('view',{style:{backgroundColor:'#ffffff',width:40,height:40}},h('vector',{'data-testid':'v',viewBox:[0,0,40,40],paths:[{d:'M0 0H20V40H0Z',fill:'#000000'}],style:{width:40,height:40}}))}",
    ))
    .unwrap();
    let display = page.layout(40, 40, 1.0).unwrap();
    let index = display.nodes.iter().position(|n| n.test_id == "v").unwrap();
    let moved = crate::scene::vector::Vector::parse(&crate::test_value(
        r##"{"viewBox":[0,0,40,40],"paths":[{"d":"M20 0H40V40H20Z","fill":"#ff0000"}]}"##,
    ))
    .unwrap()
    .values(|_| None)
    .into();
    let painted = display
        .animate_for_test(
            index,
            Visual {
                transition: Overrides {
                    paths: Some(moved),
                    ..Default::default()
                },
                ..Default::default()
            },
        )
        .rasterize()
        .unwrap();
    let at = |x: usize, y: usize| &painted.pixels.data_as_u8_slice()[(y * 40 + x) * 4..][..4];
    assert_eq!(
        at(30, 20),
        [0, 0, 0, 255],
        "the geometry moved; with no solid colour sampled the fill stayed"
    );
    assert_eq!(at(10, 20), [255, 255, 255, 255]);
}

#[test]
fn a_vector_transition_paints_the_sampled_dash_and_colour_against_its_path_length() {
    use crate::animation::transition::Overrides;
    let mut page = crate::ViewSession::new(&crate::session::tests::source(
        "function render(){return h('view',{style:{backgroundColor:'#ffffff',width:40,height:40}},h('vector',{'data-testid':'v',viewBox:[0,0,40,40],paths:[{d:'M0 20H40',stroke:'#000000',strokeWidth:8,pathLength:1,strokeDasharray:[1],strokeDashoffset:0}],style:{width:40,height:40}}))}",
    ))
    .unwrap();
    let index = page
        .layout(40, 40, 1.0)
        .unwrap()
        .nodes
        .iter()
        .position(|n| n.test_id == "v")
        .unwrap();
    let sampled = |offset: f64| -> std::sync::Arc<crate::scene::vector::PathValues> {
        crate::scene::vector::Vector::parse(&crate::test_value(&format!(
            r##"{{"viewBox":[0,0,40,40],"paths":[{{"d":"M0 20H40","stroke":"#ff0000","strokeWidth":8,"pathLength":1,"strokeDasharray":[1],"strokeDashoffset":{offset}}}]}}"##
        )))
        .unwrap()
        .values(|_| Some([255, 0, 0, 255]))
        .into()
    };
    let mut paint = |offset: f64| {
        page.layout(40, 40, 1.0)
            .unwrap()
            .animate_for_test(
                index,
                Visual {
                    transition: Overrides {
                        paths: Some(sampled(offset)),
                        ..Default::default()
                    },
                    ..Default::default()
                },
            )
            .rasterize()
            .unwrap()
    };
    let half = paint(0.5);
    let at = |x: usize| half.pixels.data_as_u8_slice()[(20 * 40 + x) * 4..][..4].to_vec();
    assert_eq!(
        at(10),
        [255, 0, 0, 255],
        "half the length drawn, in the sampled colour"
    );
    assert_eq!(at(30), [255, 255, 255, 255], "the rest not yet");
    let hidden = paint(1.0);
    assert!(
        hidden
            .pixels
            .data_as_u8_slice()
            .chunks(4)
            .all(|pixel| pixel == [255, 255, 255, 255]),
        "an offset of the whole length hides the line"
    );
}

#[test]
fn a_transitioning_background_is_painted_on_a_node_that_has_none() {
    use crate::animation::transition::Overrides;
    let mut page = crate::ViewSession::new(&crate::session::tests::source(
        "function render(){return h('view',{style:{backgroundColor:'#ffffff',width:40,height:40}},h('view',{'data-testid':'x',style:{width:20,height:20,borderRadius:4}}))}",
    ))
    .unwrap();
    let display = page.layout(40, 40, 1.0).unwrap();
    let index = display.nodes.iter().position(|n| n.test_id == "x").unwrap();
    let painted = display
        .animate_for_test(
            index,
            Visual {
                transition: Overrides {
                    background: Some([0, 0, 255, 255]),
                    ..Default::default()
                },
                ..Default::default()
            },
        )
        .rasterize()
        .unwrap();
    let at = |x: usize, y: usize| &painted.pixels.data_as_u8_slice()[(y * 40 + x) * 4..][..4];
    assert_eq!(at(10, 10), [0, 0, 255, 255]);
    // The injected fill keeps the node's rounded corner and stays inside its box.
    assert_eq!(at(0, 0), [255, 255, 255, 255]);
    assert_eq!(at(30, 30), [255, 255, 255, 255]);
}

#[test]
fn animated_subtrees_are_self_contained_spans_and_the_rest_is_unchanged() {
    use crate::scene::paint::Paint;
    let mut page = crate::ViewSession::new(&crate::session::tests::source(
        "function render(){return h('view',{style:{backgroundColor:'#ffffff',width:100,height:100,opacity:0.9}},h('view',{style:{height:20,backgroundColor:'#ff0000'}}),h('view',{'data-testid':'spin',style:{width:20,height:20,opacity:0.5,backgroundColor:'#00ff00'}},h('view',{'data-testid':'inner',style:{width:10,height:10,backgroundColor:'#0000ff'}})),h('view',{style:{height:20,backgroundColor:'#000000'}}))}",
    ))
    .unwrap();
    let display = page.layout(100, 100, 1.0).unwrap();
    let spin = display
        .nodes
        .iter()
        .position(|n| n.test_id == "spin")
        .unwrap();
    let inner = display
        .nodes
        .iter()
        .position(|n| n.test_id == "inner")
        .unwrap();
    let frame = |angle: f64| {
        let visual = |angle| Visual {
            transforms: vec![Transform::Rotate(angle)],
            ..Default::default()
        };
        let visuals = BTreeMap::from([
            (display.nodes[spin].identity.clone(), visual(angle)),
            (display.nodes[inner].identity.clone(), visual(-angle)),
        ]);
        display
            .retained
            .compose_animated(&HashMap::new(), &visuals)
            .unwrap()
    };
    let (a, b) = (frame(10.0), frame(40.0));
    assert_eq!(
        a.animated_spans().len(),
        1,
        "nested visuals share the outer span"
    );
    let (sa, sb) = (&a.animated_spans()[0], &b.animated_spans()[0]);
    assert_eq!(sa.identity, display.nodes[spin].identity);
    assert!(a.commands[..sa.commands.start] == b.commands[..sb.commands.start]);
    assert!(a.commands[sa.commands.end..] == b.commands[sb.commands.end..]);
    assert!(a.commands[sa.commands.clone()] != b.commands[sb.commands.clone()]);
    let mut depth = 0i32;
    for paint in &a.commands[sa.commands.clone()] {
        match paint {
            Paint::Clip(_) | Paint::Opacity { .. } | Paint::Backdrop { .. } => depth += 1,
            Paint::PopClip | Paint::PopOpacity | Paint::PopBackdrop => depth -= 1,
            _ => {}
        }
        assert!(depth >= 0);
    }
    assert_eq!(depth, 0, "a span's layers balance inside it");
    assert!(matches!(a.commands[sa.commands.end], Paint::Transform(_)));
    let none = display.retained.compose(&HashMap::new()).unwrap();
    assert!(none.animated_spans().is_empty());
}

#[test]
fn a_dragged_element_off_its_rest_is_a_span_and_the_rest_is_unchanged() {
    let mut page = crate::ViewSession::new(&crate::session::tests::source(
        "function render(){return h('page',{},h('view',{style:{height:20,backgroundColor:'#ff0000'}}),h('view',{'data-testid':'box',drag:'x',dragSnapPoints:[0,60],'aria-label':'Box',style:{width:40,height:40,backgroundColor:'#00ff00'}}),h('view',{style:{height:20,backgroundColor:'#000000'}}))}",
    ))
    .unwrap();
    let display = page.layout(200, 200, 1.0).unwrap();
    let node = &display.nodes[display
        .nodes
        .iter()
        .position(|n| n.test_id == "box")
        .unwrap()];
    let key = crate::scene::node::DragSnapshot::key(&node.identity);
    let frame = |at: f32| {
        display
            .retained
            .compose(&HashMap::from([(key.clone(), at)]))
            .unwrap()
    };
    let (a, b) = (frame(-20.0), frame(-35.0));
    assert_eq!(a.animated_spans().len(), 1);
    let (sa, sb) = (&a.animated_spans()[0], &b.animated_spans()[0]);
    assert_eq!(sa.identity, node.identity.to_string());
    assert!(a.commands[..sa.commands.start] == b.commands[..sb.commands.start]);
    assert!(a.commands[sa.commands.end..] == b.commands[sb.commands.end..]);
    assert!(a.commands[sa.commands.clone()] != b.commands[sb.commands.clone()]);
    assert!(
        frame(0.0).animated_spans().is_empty(),
        "at rest it draws in place"
    );
}
