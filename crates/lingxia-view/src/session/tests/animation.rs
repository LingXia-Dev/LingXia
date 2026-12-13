use super::*;
use crate::animation::{
    Definition, Effect, Timing, Wakeup,
    interpolate::{Easing, Keyframe, Track},
};
use crate::session::lifecycle::{CommitTicket, SurfaceTicket};
use std::num::NonZeroU32;

const CHART: &str = "/i:0:0";

fn authored_effect() -> String {
    serde_json::json!({"name":"enter","durationMs":100,"delayMs":0,"iterations":1,"whenReduced":"base",
        "easing":"linear","opacity":[{"offset":0,"value":0},{"offset":1,"value":1}],"transforms":[]}).to_string()
}

#[test]
fn authored_transform_can_bring_an_offscreen_node_into_the_animation_visible_set() {
    let effect = serde_json::json!({"name":"slide","durationMs":100,"delayMs":0,"iterations":1,"whenReduced":"base","easing":"linear",
      "transforms":[{"kind":"translate","x":[{"offset":0,"value":0},{"offset":1,"value":0}],
        "y":[{"offset":0,"value":-40},{"offset":1,"value":0}]}]});
    let source = tests::source(&format!(
        "function render(){{return h('view',{{}},h('view',{{style:{{height:130,flexShrink:0}}}}),h('view',{{'data-testid':'incoming',style:{{height:20,flexShrink:0,backgroundColor:'#ff0000',animation:{effect}}}}}));}}"
    ));
    let mut page = ViewSession::new(&source).unwrap();
    page.set_animation_surface(Some(SurfaceTicket::new(1)), ms(0))
        .unwrap();
    let first = automatic(&mut page, 0, true, 0.0);
    let node = first
        .nodes
        .iter()
        .find(|n| n.test_id == "incoming")
        .unwrap();
    assert_eq!(node.bounds[1], 90.0);
    assert!(page.animation_visible.contains(&*node.identity));
    let pixels = first.rasterize().unwrap();
    assert_eq!(
        &pixels.pixels.data_as_u8_slice()[(95 * 200 + 10) * 4..(95 * 200 + 10) * 4 + 4],
        &[255, 0, 0, 255]
    );
    page.animation_presented(SurfaceTicket::new(1), page.generation(), ms(0))
        .unwrap();
    assert_eq!(
        page.view_animation_wakeup(ms(10)).unwrap(),
        Wakeup::NextFrame
    );
    let last = automatic(&mut page, 110, false, 0.0);
    assert_eq!(
        last.nodes
            .iter()
            .find(|n| n.test_id == "incoming")
            .unwrap()
            .bounds[1],
        130.0
    );
    page.animation_presented(SurfaceTicket::new(1), page.generation(), ms(110))
        .unwrap();
    assert_eq!(page.view_animation_wakeup(ms(120)).unwrap(), Wakeup::None);
}

#[test]
fn a_node_resting_off_screen_slides_in_and_one_its_keyframes_never_reach_waits() {
    let effect = |to: i32| {
        serde_json::json!({"name":"enter","durationMs":100,"delayMs":0,"iterations":1,"whenReduced":"base","easing":"linear",
          "transforms":[{"kind":"translate","x":[{"offset":0,"value":0},{"offset":1,"value":0}],
            "y":[{"offset":0,"value":0},{"offset":1,"value":to}]}]})
    };
    let source = tests::source(&format!(
        "function render(){{return h('view',{{}},h('view',{{style:{{height:130,flexShrink:0}}}}),h('view',{{'data-testid':'sheet',style:{{height:20,flexShrink:0,backgroundColor:'#ff0000',animation:{}}}}}),h('view',{{'data-testid':'far',style:{{height:20,flexShrink:0,animation:{}}}}}));}}",
        effect(-40),
        effect(-5)
    ));
    let mut page = ViewSession::new(&source).unwrap();
    page.set_animation_surface(Some(SurfaceTicket::new(1)), ms(0))
        .unwrap();
    let find = |display: &DisplayList, id: &str| {
        display
            .nodes
            .iter()
            .find(|n| n.test_id == id)
            .unwrap()
            .clone()
    };
    // Both rest below the 120-high surface; only the sheet's keyframes bring it into view.
    let first = automatic(&mut page, 0, true, 0.0);
    let (sheet, far) = (find(&first, "sheet"), find(&first, "far"));
    assert_eq!((sheet.bounds[1], far.bounds[1]), (130.0, 150.0));
    assert!(page.animation_visible.contains(&*sheet.identity));
    assert!(!page.animation_visible.contains(&*far.identity));
    page.animation_presented(SurfaceTicket::new(1), page.generation(), ms(0))
        .unwrap();
    let middle = automatic(&mut page, 50, false, 0.0);
    assert_eq!(find(&middle, "sheet").bounds[1], 110.0);
    assert_eq!(find(&middle, "far").bounds[1], 150.0, "never started");
    let pixels = middle.rasterize().unwrap();
    assert_eq!(
        &pixels.pixels.data_as_u8_slice()[(115 * 200 + 10) * 4..(115 * 200 + 10) * 4 + 4],
        &[255, 0, 0, 255]
    );
}

fn automatic(page: &mut ViewSession, time: u64, rebuild: bool, offset: f32) -> DisplayList {
    page.prepare_view_animated(
        200,
        120,
        1.0,
        rebuild,
        Some(&HashMap::from([("root".into(), offset)])),
        ms(time),
        Ok,
    )
    .unwrap()
}

#[test]
fn authored_collection_uses_records_and_rolls_back_failed_pixel_builds() {
    let source = tests::source(&format!(
        "globalThis.effect={};function render(){{return h('view',{{style:{{width:40,height:40,backgroundColor:'#ff0000',animation:effect}}}});}}",
        authored_effect()
    ));
    let mut page = ViewSession::new(&source).unwrap();
    page.set_animation_surface(Some(SurfaceTicket::new(1)), ms(0))
        .unwrap();
    let first = automatic(&mut page, 0, true, 0.0);
    assert_eq!(
        first.rasterize().unwrap().pixels.data_as_u8_slice()[0..4],
        [246, 247, 251, 255]
    );
    page.animation_presented(SurfaceTicket::new(1), page.generation(), ms(0))
        .unwrap();
    automatic(&mut page, 50, false, 0.0);
    assert_eq!(page.frame_metrics().view_passes, 0);
    assert_eq!(page.frame_metrics().layout_passes, 0);
    assert_eq!(
        page.pending_animation.as_ref().unwrap().2.visuals()[CHART].opacity,
        Some(0.5)
    );
    let generation = page.generation();
    page.eval("effect={...effect,name:'replacement'}").unwrap();
    assert!(
        page.prepare_view_animated(200, 120, 1.0, true, None, ms(60), |_| Err::<(), _>(
            "failed pixels".into()
        ))
        .is_err()
    );
    assert_eq!(page.generation(), generation);
    assert!(
        page.animation_presented(SurfaceTicket::new(1), generation, ms(60))
            .unwrap()
    );
    assert_eq!(
        page.animation_inventory
            .definitions()
            .next()
            .unwrap()
            .1
            .name,
        "enter"
    );
    page.eval("effect=null").unwrap();
    automatic(&mut page, 70, true, 0.0);
    page.animation_presented(SurfaceTicket::new(1), page.generation(), ms(70))
        .unwrap();
    assert_eq!(page.animation_inventory.definitions().count(), 0);
    assert_eq!(page.view_animation_wakeup(ms(71)).unwrap(), Wakeup::None);
}

#[test]
fn authored_virtual_animation_retains_eviction_but_restarts_after_semantic_removal() {
    let source = tests::source(&format!(
        "globalThis.items=Array.from({{length:100}},(_,i)=>'item-'+i);globalThis.effect={};function render(){{return h(listTag,{{style:{{height:120}},count:items.length,itemKeys:items,height:()=>40,row:i=>h('view',{{key:items[i],'data-testid':items[i],style:{{height:40,backgroundColor:'#ff0000',...(items[i]==='item-1'?{{animation:effect}}:{{}})}}}})}});}}",
        authored_effect()
    ));
    let mut page = ViewSession::new(&source).unwrap();
    page.set_animation_surface(Some(SurfaceTicket::new(1)), ms(0))
        .unwrap();
    let first = automatic(&mut page, 0, true, 0.0);
    let id = first
        .nodes
        .iter()
        .find(|node| node.test_id == "item-1")
        .unwrap()
        .identity
        .clone();
    page.animation_presented(SurfaceTicket::new(1), page.generation(), ms(0))
        .unwrap();
    page.eval("items.unshift('inserted')").unwrap();
    automatic(&mut page, 50, true, 0.0);
    assert_eq!(
        page.pending_animation.as_ref().unwrap().2.visuals()[&id].opacity,
        Some(0.5)
    );
    page.animation_presented(SurfaceTicket::new(1), page.generation(), ms(50))
        .unwrap();
    let away = automatic(&mut page, 60, false, 2000.0);
    assert!(!away.nodes.iter().any(|node| node.identity == id));
    page.animation_presented(SurfaceTicket::new(1), page.generation(), ms(60))
        .unwrap();
    assert_eq!(page.animation_inventory.definitions().count(), 1);
    assert_eq!(page.view_animation_wakeup(ms(70)).unwrap(), Wakeup::None);
    automatic(&mut page, 110, false, 0.0);
    assert!(
        page.pending_animation
            .as_ref()
            .unwrap()
            .2
            .visuals()
            .is_empty()
    );
    page.animation_presented(SurfaceTicket::new(1), page.generation(), ms(110))
        .unwrap();
    automatic(&mut page, 120, false, 2000.0);
    page.animation_presented(SurfaceTicket::new(1), page.generation(), ms(120))
        .unwrap();
    page.eval("items=items.filter(key=>key!=='item-1')")
        .unwrap();
    assert!(
        page.prepare_view_animated(200, 120, 1.0, true, None, ms(130), |_| Err::<(), _>(
            "failed pixels".into()
        ))
        .is_err()
    );
    assert_eq!(page.animation_inventory.definitions().count(), 1);
    automatic(&mut page, 140, true, 2000.0);
    page.animation_presented(SurfaceTicket::new(1), page.generation(), ms(140))
        .unwrap();
    assert_eq!(page.animation_inventory.definitions().count(), 0);
    page.eval("items.splice(1,0,'item-1')").unwrap();
    automatic(&mut page, 150, true, 0.0);
    assert_eq!(
        page.pending_animation.as_ref().unwrap().2.visuals()[&id].opacity,
        Some(0.0)
    );
}

#[test]
fn authored_virtual_effect_requires_inventory_and_unseen_overscan_does_not_start() {
    let source = tests::source(&format!(
        "globalThis.keys=undefined;function render(){{return h(listTag,{{style:{{height:120}},count:100,itemKeys:keys,height:()=>40,row:i=>h('view',{{key:'item-'+i,'data-testid':'item-'+i,style:{{height:40,...(i===4?{{animation:{}}}:{{}})}}}})}});}}",
        authored_effect()
    ));
    let mut page = ViewSession::new(&source).unwrap();
    page.set_animation_surface(Some(SurfaceTicket::new(1)), ms(0))
        .unwrap();
    assert!(
        page.prepare_view_animated(200, 120, 1.0, true, None, ms(0), Ok)
            .err()
            .unwrap()
            .contains("require itemKeys")
    );
    assert_eq!(page.generation().get(), 0);
    page.eval("keys=Array.from({length:100},(_,i)=>'item-'+i)")
        .unwrap();
    let first = automatic(&mut page, 0, true, 0.0);
    let id = first
        .nodes
        .iter()
        .find(|node| node.test_id == "item-4")
        .unwrap()
        .identity
        .clone();
    assert!(!page.animation_visible.contains(&id));
    page.animation_presented(SurfaceTicket::new(1), page.generation(), ms(0))
        .unwrap();
    assert_eq!(page.view_animation_wakeup(ms(500)).unwrap(), Wakeup::None);
    automatic(&mut page, 500, false, 160.0);
    assert_eq!(
        page.pending_animation.as_ref().unwrap().2.visuals()[&id].opacity,
        Some(0.0)
    );
}

fn ms(time: u64) -> Duration {
    Duration::from_millis(time)
}

fn definitions() -> [(String, Definition); 1] {
    [(
        CHART.into(),
        Definition {
            keep_reduced: false,
            name: "chart".into(),
            timing: Timing::new(ms(100), ms(0), NonZeroU32::new(1)).unwrap(),
            effect: Effect::new(
                Some(
                    Track::new(
                        vec![
                            Keyframe {
                                offset: 0.0,
                                value: 0.0,
                            },
                            Keyframe {
                                offset: 1.0,
                                value: 1.0,
                            },
                        ],
                        Easing::LINEAR,
                    )
                    .unwrap(),
                ),
                vec![],
            )
            .unwrap(),
        },
    )]
}

fn page() -> ViewSession {
    let mut page = ViewSession::new(&tests::source(
        "function render(){return h('view',{},h('text',{},'Chart'));}",
    ))
    .unwrap();
    page.set_animation_surface(Some(SurfaceTicket::new(10)), ms(0))
        .unwrap();
    page
}

fn prepare(page: &mut ViewSession, now: u64, rebuild: bool) -> Option<f64> {
    page.prepare_animated(
        200,
        100,
        1.0,
        rebuild,
        None,
        ms(now),
        definitions(),
        [CHART],
        |display| {
            assert_eq!(display.nodes.len(), 2);
            assert_eq!(display.nodes[0].identity, CHART);
            Ok(())
        },
    )
    .unwrap();
    page.pending_animation
        .as_ref()
        .unwrap()
        .2
        .visuals()
        .get(CHART)
        .and_then(|visual| visual.opacity)
}

#[test]
fn preparation_does_not_start_time_and_animation_frames_reuse_layout() {
    let mut page = page();
    assert_eq!(prepare(&mut page, 0, true), Some(0.0));
    assert_eq!(prepare(&mut page, 500, true), Some(0.0));
    let generation = page.generation();
    assert_eq!(
        page.animation_wakeup(ms(500), [CHART]).unwrap(),
        Wakeup::None
    );
    assert!(
        page.animation_presented(SurfaceTicket::new(10), generation, ms(600))
            .unwrap()
    );
    assert_eq!(prepare(&mut page, 650, false), Some(0.5));
    assert_eq!(page.frame_metrics().view_passes, 0);
    assert_eq!(page.frame_metrics().layout_passes, 0);
    assert_eq!(page.frame_metrics().text_us, 0);
    assert!(
        page.animation_presented(SurfaceTicket::new(10), page.generation(), ms(650))
            .unwrap()
    );
    assert_eq!(prepare(&mut page, 700, false), None);
    assert!(
        page.animation_presented(SurfaceTicket::new(10), page.generation(), ms(700))
            .unwrap()
    );
    assert_eq!(
        page.animation_wakeup(ms(700), [CHART]).unwrap(),
        Wakeup::None
    );
}

#[test]
fn failed_build_and_bad_acknowledgements_preserve_the_valid_candidate() {
    let mut page = page();
    prepare(&mut page, 10, true);
    let generation = page.generation();
    let result = page.prepare_animated(
        200,
        100,
        1.0,
        true,
        None,
        ms(20),
        definitions(),
        [CHART],
        |_| Err::<(), _>("injected paint failure".into()),
    );
    assert!(result.is_err());
    assert_eq!(page.generation(), generation);
    assert!(
        !page
            .animation_presented(SurfaceTicket::new(11), generation, ms(30))
            .unwrap()
    );
    assert!(
        !page
            .animation_presented(
                SurfaceTicket::new(10),
                CommitTicket::new(generation.get() + 1),
                ms(30)
            )
            .unwrap()
    );
    assert!(
        page.animation_presented(SurfaceTicket::new(10), generation, ms(9))
            .is_err()
    );
    assert!(
        page.animation_presented(SurfaceTicket::new(10), generation, ms(30))
            .unwrap()
    );
    assert_eq!(prepare(&mut page, 80, false), Some(0.5));
}

#[test]
fn surface_replacement_and_parking_reject_old_callbacks_and_preserve_active_time() {
    let mut page = page();
    prepare(&mut page, 0, true);
    assert!(
        page.animation_presented(SurfaceTicket::new(10), page.generation(), ms(0))
            .unwrap()
    );
    prepare(&mut page, 20, false);
    let old = page.generation();
    page.set_animation_surface(None, ms(20)).unwrap();
    assert!(
        !page
            .animation_presented(SurfaceTicket::new(10), old, ms(50))
            .unwrap()
    );
    assert_eq!(
        page.animation_wakeup(ms(500), [CHART]).unwrap(),
        Wakeup::None
    );
    page.set_animation_surface(Some(SurfaceTicket::new(11)), ms(1000))
        .unwrap();
    assert!((prepare(&mut page, 1030, false).unwrap() - 0.5).abs() < 1e-12);
    let current = page.generation();
    assert!(
        !page
            .animation_presented(SurfaceTicket::new(10), old, ms(1030))
            .unwrap()
    );
    assert!(
        page.animation_presented(SurfaceTicket::new(11), current, ms(1030))
            .unwrap()
    );
    prepare(&mut page, 1040, false);
    let replaced = page.generation();
    page.set_animation_surface(Some(SurfaceTicket::new(12)), ms(1040))
        .unwrap();
    assert!(
        !page
            .animation_presented(SurfaceTicket::new(11), replaced, ms(1040))
            .unwrap()
    );
    assert!((prepare(&mut page, 1050, false).unwrap() - 0.7).abs() < 1e-12);
}

#[test]
fn ordinary_frames_and_reset_cannot_acknowledge_old_animation_candidates() {
    let mut page = page();
    prepare(&mut page, 0, true);
    let old = page.generation();
    page.layout(200, 100, 1.0).unwrap();
    assert!(
        !page
            .animation_presented(SurfaceTicket::new(10), old, ms(20))
            .unwrap()
    );
    assert_eq!(prepare(&mut page, 50, false), Some(0.0));
    assert!(
        page.animation_presented(SurfaceTicket::new(10), page.generation(), ms(50))
            .unwrap()
    );
    prepare(&mut page, 70, false);
    let old = page.generation();
    page.reset().unwrap();
    assert!(
        !page
            .animation_presented(SurfaceTicket::new(10), old, ms(80))
            .unwrap()
    );
    assert_eq!(prepare(&mut page, 100, true), Some(0.0));
}

#[test]
fn keyed_virtual_row_animation_survives_reorder_and_window_eviction() {
    let source = tests::source(
        "globalThis.items=Array.from({length:100},(_,i)=>'item-'+i);
         function render(){return h(listTag,{style:{height:120},count:items.length,itemKeys:items,
           height:()=>40,row:i=>h('text',{key:items[i],'data-testid':items[i]},items[i])});}",
    );
    let mut page = ViewSession::new(&source).unwrap();
    let initial = page.layout(200, 120, 1.0).unwrap();
    // Unrealized rows are estimated at the measured rows' 40 px.
    assert_eq!(
        initial.nodes[0].scroll.as_ref().unwrap().max_offset,
        100.0 * 40.0 - 120.0,
        "unrealized rows must contribute their estimated scroll extent"
    );
    let item = initial
        .nodes
        .iter()
        .find(|node| node.test_id == "item-1")
        .unwrap();
    let identity = item.identity.clone();
    let old_y = item.bounds[1];
    let scroll = initial.nodes[0].scroll.as_ref().unwrap().id.clone();
    page.set_animation_surface(Some(SurfaceTicket::new(10)), ms(0))
        .unwrap();
    let definition = definitions()[0].1.clone();
    let prepare = |page: &mut ViewSession, now, rebuild, offset, visible| {
        page.prepare_animated(
            200,
            120,
            1.0,
            rebuild,
            Some(&HashMap::from([(scroll.clone(), offset)])),
            ms(now),
            [(identity.to_string(), definition.clone())],
            if visible { vec![&*identity] } else { vec![] },
            Ok,
        )
        .unwrap_or_else(|error| panic!("frame at {now}ms: {error}"))
    };
    prepare(&mut page, 0, false, 0.0, true);
    page.animation_presented(SurfaceTicket::new(10), page.generation(), ms(0))
        .unwrap();
    page.eval("items.splice(0,0,'inserted')").unwrap();
    let moved = prepare(&mut page, 50, true, 0.0, true);
    let item = moved
        .nodes
        .iter()
        .find(|node| node.test_id == "item-1")
        .unwrap();
    assert_eq!(item.identity, identity);
    assert!(item.bounds[1] > old_y);
    assert_eq!(
        page.pending_animation.as_ref().unwrap().2.visuals()[&identity].opacity,
        Some(0.5)
    );
    page.animation_presented(SurfaceTicket::new(10), page.generation(), ms(50))
        .unwrap();
    let away = prepare(&mut page, 60, false, 2000.0, false);
    assert!(away.nodes[0].scroll.as_ref().unwrap().offset > 1500.0);
    assert!(!away.nodes.iter().any(|node| node.test_id == "item-1"));
    page.animation_presented(SurfaceTicket::new(10), page.generation(), ms(60))
        .unwrap();
    let returned = prepare(&mut page, 110, false, 0.0, true);
    assert_eq!(
        returned
            .nodes
            .iter()
            .find(|node| node.test_id == "item-1")
            .unwrap()
            .identity,
        identity
    );
    assert!(
        page.pending_animation
            .as_ref()
            .unwrap()
            .2
            .visuals()
            .is_empty(),
        "completed entrance must not restart"
    );
    page.eval("items[2]='replacement'").unwrap();
    let replaced = page.layout(200, 120, 1.0).unwrap();
    assert!(!replaced.nodes.iter().any(|node| node.identity == identity));
    assert_ne!(
        replaced
            .nodes
            .iter()
            .find(|node| node.test_id == "replacement")
            .unwrap()
            .identity,
        identity
    );
}

#[test]
fn view_wire_requires_matching_definition_and_presentation_aware_rendering() {
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../../packages/lingxia-view/tests/fixtures/animations.json"
    ))
    .unwrap();
    let payload = fixture["chart-in"].to_string();
    let source = tests::source(&format!(
        "function render(){{return h('view',{{style:{{width:40,height:40,backgroundColor:'#ff0000',animation:{payload}}}}});}}"
    ));
    let mut page = ViewSession::new(&source).unwrap();
    let error = page.layout(80, 80, 1.0).err().unwrap();
    assert!(
        error.contains("requires animation presentation scheduling"),
        "{error}"
    );
    assert_eq!(page.generation().get(), 0);
    page.set_animation_surface(Some(SurfaceTicket::new(1)), ms(0))
        .unwrap();
    let definition = crate::animation::decode_definition(&crate::test_value(&payload)).unwrap();
    let mut wrong = definition.clone();
    wrong.name = "different".into();
    assert!(
        page.prepare_animated(
            80,
            80,
            1.0,
            true,
            None,
            ms(0),
            [(CHART.into(), wrong)],
            [CHART],
            Ok
        )
        .is_err()
    );
    assert_eq!(page.generation().get(), 0);
    let first = page
        .prepare_animated(
            80,
            80,
            1.0,
            true,
            None,
            ms(0),
            [(CHART.into(), definition.clone())],
            [CHART],
            Ok,
        )
        .unwrap();
    assert!((first.nodes[0].bounds[2] - 38.4).abs() < 0.001);
    let initial = first.rasterize().unwrap();
    assert_eq!(
        &initial.pixels.data_as_u8_slice()[(20 * 80 + 20) * 4..(20 * 80 + 20) * 4 + 4],
        &[246, 247, 251, 255]
    );
    assert!(
        page.animation_presented(SurfaceTicket::new(1), page.generation(), ms(0))
            .unwrap()
    );
    let next = page
        .prepare_animated(
            80,
            80,
            1.0,
            false,
            None,
            ms(175),
            [(CHART.into(), definition)],
            [CHART],
            Ok,
        )
        .unwrap();
    assert_eq!(page.frame_metrics().view_passes, 0);
    assert_eq!(page.frame_metrics().layout_passes, 0);
    let next = next.rasterize().unwrap();
    let pixel = &next.pixels.data_as_u8_slice()[(20 * 80 + 20) * 4..(20 * 80 + 20) * 4 + 4];
    assert!(pixel[0] > 250 && pixel[1] < 50 && pixel[2] < 50);
    assert!(
        page.prepare_native(80, 80, 1.0, false, None, Ok)
            .err()
            .unwrap()
            .contains("requires animation presentation scheduling")
    );
}

#[test]
fn a_covered_window_runs_finite_animations_to_completion_and_parks_looping_ones() {
    let fade = authored_effect();
    let pulse = serde_json::json!({"name":"pulse","durationMs":100,"delayMs":0,"iterations":null,"whenReduced":"base",
        "easing":"linear","opacity":[{"offset":0,"value":0},{"offset":1,"value":1}],"transforms":[]});
    let source = tests::source(&format!(
        "function render(){{return h('view',{{}},h('view',{{style:{{height:20,animation:{fade}}}}}),h('view',{{style:{{height:20,animation:{pulse}}}}}));}}"
    ));
    let mut page = ViewSession::new(&source).unwrap();
    page.set_animation_surface(Some(SurfaceTicket::new(1)), ms(0))
        .unwrap();
    automatic(&mut page, 0, true, 0.0);
    page.animation_presented(SurfaceTicket::new(1), page.generation(), ms(0))
        .unwrap();
    page.set_animation_covered(true);
    assert_eq!(
        page.view_animation_wakeup(ms(10)).unwrap(),
        Wakeup::NextFrame,
        "the fade runs on behind other windows"
    );
    automatic(&mut page, 110, false, 0.0);
    page.animation_presented(SurfaceTicket::new(1), page.generation(), ms(110))
        .unwrap();
    assert_eq!(
        page.view_animation_wakeup(ms(120)).unwrap(),
        Wakeup::None,
        "only the pulse is left, and it parks"
    );
    page.set_animation_covered(false);
    assert_eq!(
        page.view_animation_wakeup(ms(120)).unwrap(),
        Wakeup::NextFrame
    );
}

#[test]
fn an_endless_spin_keeps_frames_coming_but_leaves_the_page_settled_while_finite_motion_waits() {
    let spin = serde_json::json!({"name":"spin","durationMs":800,"delayMs":0,"iterations":null,"whenReduced":"base","easing":"linear",
      "transforms":[{"kind":"rotate","angle":[{"offset":0,"value":0},{"offset":1,"value":360}]}]});
    let source = tests::source(&format!(
        "function render(){{return h('view',{{}},h('view',{{'data-testid':'spin',style:{{width:20,height:20,backgroundColor:'#ff0000',animation:{spin}}}}}),h('view',{{'data-testid':'fade',style:{{width:20,height:20,backgroundColor:'#00ff00',animation:{}}}}}));}}",
        authored_effect()
    ));
    let mut page = ViewSession::new(&source).unwrap();
    page.set_animation_surface(Some(SurfaceTicket::new(1)), ms(0))
        .unwrap();
    automatic(&mut page, 0, true, 0.0);
    page.animation_presented(SurfaceTicket::new(1), page.generation(), ms(0))
        .unwrap();
    // The 100 ms fade still runs: the page is moving.
    assert_eq!(
        page.view_animation_wakeup(ms(10)).unwrap(),
        Wakeup::NextFrame
    );
    assert!(page.view_animation_moving(ms(10)).unwrap());
    automatic(&mut page, 110, false, 0.0);
    page.animation_presented(SurfaceTicket::new(1), page.generation(), ms(110))
        .unwrap();
    // Only the spin is left: frames keep coming, yet nothing that ends is running.
    assert_eq!(
        page.view_animation_wakeup(ms(120)).unwrap(),
        Wakeup::NextFrame
    );
    assert!(!page.view_animation_moving(ms(120)).unwrap());
}

#[test]
fn a_fade_in_draws_nothing_at_zero_and_composites_only_while_partial() {
    let source = tests::source(&format!(
        "globalThis.effect={};function render(){{return h('view',{{style:{{width:40,height:40,backgroundColor:'#ff0000',animation:effect}}}},h('text',{{}},'abc'));}}",
        authored_effect()
    ));
    let mut page = ViewSession::new(&source).unwrap();
    page.set_animation_surface(Some(SurfaceTicket::new(1)), ms(0))
        .unwrap();
    let start = automatic(&mut page, 0, true, 0.0).cost();
    assert_eq!((start.layers, start.glyphs), (0, 0), "{start:?}");
    page.animation_presented(SurfaceTicket::new(1), page.generation(), ms(0))
        .unwrap();
    let middle = automatic(&mut page, 50, false, 0.0).cost();
    assert!(middle.layers >= 1 && middle.glyphs == 3, "{middle:?}");
    page.animation_presented(SurfaceTicket::new(1), page.generation(), ms(50))
        .unwrap();
    let end = automatic(&mut page, 110, false, 0.0).cost();
    assert_eq!((end.layers, end.glyphs), (0, 3), "{end:?}");
}

#[test]
fn a_spinner_frame_that_neither_renders_nor_scrolls_composes_the_scene_once() {
    let spin = serde_json::json!({"name":"spin","durationMs":800,"delayMs":0,"iterations":null,"whenReduced":"base","easing":"linear",
      "transforms":[{"kind":"rotate","angle":[{"offset":0,"value":0},{"offset":1,"value":360}]}]});
    let source = tests::source(&format!(
        "function render(){{return h('view',{{}},h('view',{{style:{{width:20,height:20,backgroundColor:'#ff0000',animation:{spin}}}}}),h('text',{{}},'still'));}}"
    ));
    let mut page = ViewSession::new(&source).unwrap();
    page.set_animation_surface(Some(SurfaceTicket::new(1)), ms(0))
        .unwrap();
    let composes = || crate::scene::retained::COMPOSES.with(std::cell::Cell::get);
    let mut angles = Vec::new();
    for (time, rebuild) in [(0, true), (16, false), (32, false), (48, false)] {
        let before = composes();
        let display = automatic(&mut page, time, rebuild, 0.0);
        page.animation_presented(SurfaceTicket::new(1), page.generation(), ms(time))
            .unwrap();
        angles.push(display.nodes[1].visible_bounds);
        if time >= 32 {
            assert_eq!(composes() - before, 1, "frame at {time} ms");
        }
    }
    assert_ne!(angles[2], angles[3], "the spinner still turns");
}

fn spin() -> serde_json::Value {
    serde_json::json!({"name":"spin","durationMs":800,"delayMs":0,"iterations":null,"whenReduced":"base","easing":"linear",
      "transforms":[{"kind":"rotate","angle":[{"offset":0,"value":0},{"offset":1,"value":360}]}]})
}

#[test]
fn a_list_scrolled_while_a_row_spins_windows_at_rest_and_composes_once_a_frame() {
    let source = tests::source(&format!(
        "globalThis.keys=Array.from({{length:100}},(_,i)=>'r'+i);function render(){{return h(listTag,{{style:{{height:120}},count:100,itemKeys:keys,height:()=>40,row:i=>h('view',{{key:'r'+i,'data-testid':'r'+i,style:{{height:40,...(i===6?{{animation:{}}}:{{}})}}}})}});}}",
        spin()
    ));
    let mut page = ViewSession::new(&source).unwrap();
    page.set_animation_surface(Some(SurfaceTicket::new(1)), ms(0))
        .unwrap();
    let composes = || crate::scene::retained::COMPOSES.with(std::cell::Cell::get);
    let row = |display: &DisplayList, id: &str| {
        display
            .nodes
            .iter()
            .find(|n| n.test_id == id)
            .map(|n| n.identity.clone())
    };
    automatic(&mut page, 0, true, 0.0);
    page.animation_presented(SurfaceTicket::new(1), page.generation(), ms(0))
        .unwrap();
    let (mut once, mut time) = (0, 0);
    let mut spinner = None;
    for offset in [200.0, 202.0, 204.0, 206.0, 2000.0, 2002.0, 2004.0] {
        time += 16;
        let before = composes();
        let display = automatic(&mut page, time, false, offset);
        page.animation_presented(SurfaceTicket::new(1), page.generation(), ms(time))
            .unwrap();
        // The rows shown are those the offset puts on screen, the spinner's included.
        let first = (offset / 40.0) as usize;
        assert!(row(&display, &format!("r{first}")).is_some(), "at {offset}");
        if offset < 1000.0 {
            let id = row(&display, "r6").unwrap();
            assert!(page.animation_visible.contains(&id), "spinning at {offset}");
            spinner = Some(id);
        } else {
            assert!(row(&display, "r6").is_none(), "evicted at {offset}");
        }
        if page.frame_metrics().view_passes == 0 {
            assert_eq!(composes() - before, 1, "frame at {offset}");
            once += 1;
        }
    }
    // As for a list without animation, the first two frames at a new offset render; the rest do not.
    assert!(once >= 3, "{once} frames kept their window");
    assert!(!page.animation_visible.contains(&spinner.unwrap()));
}

#[test]
fn a_popover_flips_from_the_layout_at_rest_during_an_animated_scroll() {
    let module = tests::source(&format!(
        "function render(){{return h('page',{{}},h('view',{{'data-testid':'spinner',style:{{width:20,height:20,animation:{}}}}}),h('scroll',{{'data-testid':'s',style:{{height:300}}}},h('view',{{style:{{height:200}}}}),h('view',{{id:'a',style:{{marginLeft:100,width:40,height:20}}}}),h('view',{{style:{{height:600}}}})),h('popover',{{id:'tip',mode:'manual',open:true,anchor:'a','data-testid':'tip',className:'side-top:bg-red side-bottom:bg-blue',style:{{positionArea:'top',width:80,height:60}}}}));}}",
        spin()
    ))
    .replace(
        "__lingxiaPublish(render);",
        "configureClasses([{name:'side-top:bg-red',when:{state:'sideTop'},style:{backgroundColor:'#ff0000'}},{name:'side-bottom:bg-blue',when:{state:'sideBottom'},style:{backgroundColor:'#0000ff'}}]);__lingxiaPublish(render);",
    );
    let mut page = ViewSession::new(&module).unwrap();
    page.set_animation_surface(Some(SurfaceTicket::new(1)), ms(0))
        .unwrap();
    let frame = |page: &mut ViewSession, time: u64, rebuild: bool, offset: f32| {
        let scroll = page
            .retained
            .as_ref()
            .and_then(|retained| retained.nodes.iter().find(|n| n.test_id == "s"))
            .map(|n| n.identity.to_string());
        let offsets: HashMap<String, f32> = scroll.into_iter().map(|id| (id, offset)).collect();
        let display = page
            .prepare_view_animated(300, 400, 1.0, rebuild, Some(&offsets), ms(time), Ok)
            .unwrap();
        page.animation_presented(SurfaceTicket::new(1), page.generation(), ms(time))
            .unwrap();
        display
    };
    let side = |page: &ViewSession| {
        page.paint_records
            .as_ref()
            .unwrap()
            .iter()
            .find(|record| &*record.test_id == "tip")
            .and_then(|record| record.string(crate::protocol::field::BACKGROUND))
            .map(str::to_owned)
    };
    let angle = |display: &DisplayList| {
        display
            .nodes
            .iter()
            .find(|n| n.test_id == "spinner")
            .unwrap()
            .bounds
    };
    let start = frame(&mut page, 0, true, 0.0);
    assert_eq!(side(&page).as_deref(), Some("#ff0000"));
    let composes = || crate::scene::retained::COMPOSES.with(std::cell::Cell::get);
    let before = composes();
    let moving = frame(&mut page, 16, false, 40.0);
    assert_eq!(composes() - before, 1, "an animated scroll composes once");
    assert_eq!(side(&page).as_deref(), Some("#ff0000"));
    // The anchor scrolls to 20 pt from the top: no room above, so it flips while the spinner turns.
    let flipped = frame(&mut page, 32, false, 180.0);
    assert_eq!(side(&page).as_deref(), Some("#0000ff"));
    let tip = flipped.nodes.iter().find(|n| n.test_id == "tip").unwrap();
    assert!(tip.bounds[1] >= 40.0, "below its anchor: {:?}", tip.bounds);
    assert_ne!(angle(&start), angle(&moving));
    assert_ne!(angle(&moving), angle(&flipped));
}

/// `requestAnimationFrame` is a View global driven by the page's frames: callbacks run once at the
/// next frame of a shown page, all with that frame's `performance.now()` timestamp; one queued
/// inside a callback waits for the frame after; a cancelled one never runs; a covered page keeps
/// them.
#[test]
fn request_animation_frame_runs_at_the_next_frame_of_a_shown_page() {
    let source = tests::source("function render(){return h('view',{})}");
    let mut page = ViewSession::new(&source).unwrap();
    page.set_animation_surface(Some(SurfaceTicket::new(1)), ms(0))
        .unwrap();
    let read = |page: &ViewSession| -> String {
        page.execute(|| {
            page.context
                .eval::<String>(rong::Source::from_bytes("seen.join(',')"))
                .map_err(|e| crate::engine::js_error(&page.context, e))
        })
        .unwrap()
    };
    assert_eq!(page.view_animation_wakeup(ms(1)).unwrap(), Wakeup::None);
    page.eval(
        "globalThis.seen=[];\
         requestAnimationFrame(t=>{seen.push(typeof t,t<=performance.now());globalThis.first=t;\
           requestAnimationFrame(t2=>seen.push('next',t2>=first));});\
         requestAnimationFrame(t=>seen.push(t===first?'same':'other'));\
         cancelAnimationFrame(requestAnimationFrame(()=>seen.push('cancelled')));",
    )
    .unwrap();
    assert_eq!(
        page.view_animation_wakeup(ms(1)).unwrap(),
        Wakeup::NextFrame
    );
    page.set_animation_covered(true);
    page.canvas_frame(ms(16)).unwrap();
    assert_eq!(read(&page), "", "a covered page keeps its callbacks");
    page.set_animation_covered(false);
    page.canvas_frame(ms(32)).unwrap();
    assert_eq!(read(&page), "number,true,same");
    assert_eq!(
        page.view_animation_wakeup(ms(33)).unwrap(),
        Wakeup::NextFrame
    );
    page.canvas_frame(ms(48)).unwrap();
    assert_eq!(read(&page), "number,true,same,next,true");
    assert_eq!(page.view_animation_wakeup(ms(49)).unwrap(), Wakeup::None);
}

/// `requestAnimationFrame` callbacks queued before the page's first show, and while it is hidden,
/// wait for its next shown frame, and their timestamp is on `performance.now()`'s clock: no
/// earlier than when they were queued, no later than when they ran.
#[test]
fn request_animation_frame_waits_for_the_first_show_and_while_hidden() {
    let source = tests::source("function render(){return h('view',{})}");
    let mut page = ViewSession::new(&source).unwrap();
    let read = |page: &ViewSession| -> String {
        page.execute(|| {
            page.context
                .eval::<String>(rong::Source::from_bytes("seen.join(',')"))
                .map_err(|e| crate::engine::js_error(&page.context, e))
        })
        .unwrap()
    };
    let queue = "globalThis.seen=[];{const before=performance.now();\
         requestAnimationFrame(t=>seen.push(t>=before&&t<=performance.now()));}";
    page.eval(queue).unwrap();
    assert_eq!(page.view_animation_wakeup(ms(1)).unwrap(), Wakeup::None);
    page.canvas_frame(ms(16)).unwrap();
    assert_eq!(read(&page), "", "kept before the first show");
    let surface = Some(SurfaceTicket::new(1));
    page.set_animation_surface(surface, ms(20)).unwrap();
    assert_eq!(
        page.view_animation_wakeup(ms(20)).unwrap(),
        Wakeup::NextFrame
    );
    page.canvas_frame(ms(32)).unwrap();
    assert_eq!(read(&page), "true", "runs at the first shown frame");

    page.set_animation_target(surface, false, ms(40)).unwrap();
    page.eval(queue).unwrap();
    assert_eq!(page.view_animation_wakeup(ms(41)).unwrap(), Wakeup::None);
    page.canvas_frame(ms(48)).unwrap();
    assert_eq!(read(&page), "", "kept while hidden");
    page.set_animation_target(surface, true, ms(60)).unwrap();
    assert_eq!(
        page.view_animation_wakeup(ms(60)).unwrap(),
        Wakeup::NextFrame
    );
    page.canvas_frame(ms(64)).unwrap();
    assert_eq!(read(&page), "true", "runs when shown again");
}

/// `frameCallbacks` counts the frames of the last second that ran script frame callbacks; frames
/// with nothing queued add none.
#[test]
fn frame_callbacks_count_the_frames_that_ran_them_over_a_second() {
    let source = tests::source("function render(){return h('view',{})}");
    let mut page = ViewSession::new(&source).unwrap();
    page.set_animation_surface(Some(SurfaceTicket::new(1)), ms(0))
        .unwrap();
    page.eval("globalThis.on=true;const tick=()=>{if(on)requestAnimationFrame(tick)};tick();")
        .unwrap();
    let mut counted = 0;
    for frame in 1..=60 {
        page.canvas_frame(ms(frame * 16)).unwrap();
        counted = page.frame_callbacks(ms(frame * 16));
    }
    assert_eq!(counted, 60);
    page.eval("on=false").unwrap();
    for frame in 61..=130 {
        page.canvas_frame(ms(frame * 16)).unwrap();
        counted = page.frame_callbacks(ms(frame * 16));
    }
    assert_eq!(counted, 0, "a second of frames without callbacks");
}
