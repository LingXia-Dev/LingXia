use crate::scene::test_prelude::*;

#[test]
fn flex_basis_is_independent_of_growth_in_both_axes() {
    for (axis, size, index) in [("row", "width", 2), ("column", "height", 3)] {
        for (basis, expected) in [
            ("", [125.0, 175.0]),
            (",flexBasis:'auto'", [125.0, 175.0]),
            (",flexBasis:0", [150.0, 150.0]),
            (",flexBasis:'25%'", [150.0, 150.0]),
        ] {
            let source = crate::session::tests::source(&format!(
                "function render(){{return h('view',{{style:{{flexDirection:'{axis}',width:300,height:300}}}},h('view',{{'data-testid':'a',style:{{{size}:50,flexGrow:1{basis}}}}}),h('view',{{'data-testid':'b',style:{{{size}:100,flexGrow:1{basis}}}}}))}}"
            ));
            let mut page = crate::ViewSession::new(&source).unwrap();
            for scale in [1.0, 2.0] {
                let display = page.layout(600, 600, scale).unwrap();
                for (id, wanted) in ["a", "b"].into_iter().zip(expected) {
                    let actual = display
                        .nodes
                        .iter()
                        .find(|node| node.test_id == id)
                        .unwrap()
                        .bounds[index];
                    assert!(
                        (actual - wanted).abs() < 0.01,
                        "{axis} {basis} scale={scale}: {actual} vs {wanted}"
                    );
                }
            }
        }
    }
}

#[test]
fn percentage_basis_recomputes_after_parent_resize() {
    let source = crate::session::tests::source(
        "function render(){const wide=useLocal(false);return h('view',{},h('view',{style:{flexDirection:'row',width:wide.value?240:160}},h('view',{'data-testid':'half',style:{flexBasis:'50%',height:20,flexShrink:0}})),h('button',{'data-testid':'resize',onClick:()=>wide.set(!wide.value)},'Resize'))}",
    );
    let mut page = crate::ViewSession::new(&source).unwrap();
    let display = page.layout(300, 300, 1.0).unwrap();
    assert_eq!(
        display
            .nodes
            .iter()
            .find(|n| n.test_id == "half")
            .unwrap()
            .bounds[2],
        80.0
    );
    let button = display
        .nodes
        .iter()
        .find(|n| n.test_id == "resize")
        .unwrap();
    page.click(page.generation(), button.on_click.unwrap())
        .unwrap();
    let display = page.layout(300, 300, 1.0).unwrap();
    assert_eq!(
        display
            .nodes
            .iter()
            .find(|n| n.test_id == "half")
            .unwrap()
            .bounds[2],
        120.0
    );
}
#[test]
fn flex_wrap_reflows_items_with_gaps_and_reverse_order() {
    for mode in ["nowrap", "wrap", "wrap-reverse"] {
        let source = crate::session::tests::source(&format!(
            "function render(){{return h('view',{{}},h('view',{{'data-testid':'wrap',style:{{flexDirection:'row',flexWrap:'{mode}',gap:10}}}},[0,1,2].map(i=>h('view',{{key:String(i),'data-testid':'item'+i,style:{{width:70,height:20,flexShrink:0}}}}))))}}"
        ));
        let mut page = crate::ViewSession::new(&source).unwrap();
        let display = page.layout(150, 200, 1.0).unwrap();
        let bounds = |id: &str| {
            display
                .nodes
                .iter()
                .find(|node| node.test_id == id)
                .unwrap()
                .bounds
        };
        assert_eq!(bounds("item1")[0], 80.0);
        if mode == "nowrap" {
            assert_eq!(bounds("item2")[0], 160.0);
            assert_eq!(bounds("wrap")[3], 20.0);
        } else {
            assert_eq!(bounds("wrap")[3], 50.0);
            assert_eq!(bounds("item2")[0], 0.0);
            assert_eq!(
                (bounds("item0")[1], bounds("item2")[1]),
                if mode == "wrap" {
                    (0.0, 30.0)
                } else {
                    (30.0, 0.0)
                }
            );
            let narrow = page.layout(70, 200, 1.0).unwrap();
            assert_eq!(
                narrow
                    .nodes
                    .iter()
                    .find(|node| node.test_id == "wrap")
                    .unwrap()
                    .bounds[3],
                80.0
            );
        }
    }
}
#[test]
fn unlabeled_composed_controls_are_named_by_their_descendant_text() {
    let module = crate::session::tests::source(
        "function render(){return h('view',{},h('button',{'data-testid':'open',onClick(){}},h('image',{src:'icon',alt:'Mail',style:{width:16,height:16}}),h('view',{},h('text',{},'Inbox'),' 3 unread ')),h('button',{'data-testid':'labeled','aria-label':'Compose'},h('text',{},'New')),h('switch',{'data-testid':'sync','aria-label':'Sync mail',value:true},'Sync'))}",
    );
    let mut page = crate::ViewSession::new(&module).unwrap();
    let layout = page.layout(300, 200, 1.0).unwrap();
    let name = |id: &str| {
        layout
            .nodes
            .iter()
            .find(|node| node.test_id == id)
            .unwrap()
            .text
            .clone()
    };
    assert_eq!(name("open"), "Mail Inbox 3 unread");
    assert_eq!(name("labeled"), "Compose");
    assert_eq!(name("sync"), "Sync mail");
}
#[test]
fn composed_button_lays_out_content_and_groups_semantics_at_each_scale() {
    for scale in [1.0, 2.0] {
        let module = crate::session::tests::source(
            "function render(){const n=useLocal(0);return h('view',{},h('button',{'data-testid':'action','aria-label':'Open inbox',style:{padding:16,width:240,backgroundColor:'#ffffff'},onClick:()=>n.set(n.value+1)},h('view',{style:{gap:4}},h('text',{'data-testid':'title',style:{fontSize:18}},'Inbox'),h('text',{'data-testid':'description',style:{fontSize:12}},'Unread '+n.value))))}",
        );
        let mut page = crate::ViewSession::new(&module).unwrap();
        let first = page.layout(300, 200, scale).unwrap();
        let button = first
            .nodes
            .iter()
            .find(|node| node.test_id == "action")
            .unwrap();
        let title = first
            .nodes
            .iter()
            .find(|node| node.test_id == "title")
            .unwrap();
        let description = first
            .nodes
            .iter()
            .find(|node| node.test_id == "description")
            .unwrap();
        assert_eq!(button.text, "Open inbox");
        assert_eq!(button.accessibility_hidden, None);
        assert_eq!(title.accessibility_hidden, Some(true));
        assert_eq!(description.accessibility_hidden, Some(true));
        assert_eq!(title.bounds[0], button.bounds[0] + 16.0);
        assert!(description.bounds[1] >= title.bounds[1] + title.bounds[3]);
        assert!(
            description.bounds[1] + description.bounds[3] <= button.bounds[1] + button.bounds[3]
        );
        let old_content = button.button_content.clone();
        let old_bounds = button.bounds;
        let generation = page.generation();
        let callback = button.on_click.unwrap();
        first.rasterize().unwrap();
        assert!(page.click(generation, callback).unwrap());
        let second = page.layout(300, 200, scale).unwrap();
        let changed = second
            .nodes
            .iter()
            .find(|node| node.test_id == "action")
            .unwrap();
        assert_ne!(
            old_content, changed.button_content,
            "child changes invalidate gesture rebinding"
        );
        assert_eq!(changed.bounds, old_bounds);
        assert!(!page.click(generation, callback).unwrap());
    }
}

#[test]
fn composed_checkbox_lays_out_content_and_groups_semantics_at_each_scale() {
    for scale in [1.0, 2.0] {
        let module = crate::session::tests::source(
            "function render(){const n=useLocal(0);return h('view',{},h('checkbox',{value:n.value%2===1,'data-testid':'action','aria-label':'Open inbox',style:{padding:16,width:240,backgroundColor:'#ffffff'},onChange:()=>n.set(n.value+1)},h('view',{style:{gap:4}},h('text',{'data-testid':'title',style:{fontSize:18}},'Inbox'),h('text',{'data-testid':'description',style:{fontSize:12}},'Unread '+n.value))))}",
        );
        let mut page = crate::ViewSession::new(&module).unwrap();
        let first = page.layout(300, 200, scale).unwrap();
        let button = first
            .nodes
            .iter()
            .find(|node| node.test_id == "action")
            .unwrap();
        let title = first
            .nodes
            .iter()
            .find(|node| node.test_id == "title")
            .unwrap();
        let description = first
            .nodes
            .iter()
            .find(|node| node.test_id == "description")
            .unwrap();
        assert_eq!(button.text, "Open inbox");
        assert_eq!(button.checked, Some(false));
        assert_eq!(button.accessibility_hidden, None);
        assert_eq!(title.accessibility_hidden, Some(true));
        assert_eq!(description.accessibility_hidden, Some(true));
        assert_eq!(title.bounds[0], button.bounds[0] + 16.0);
        assert!(description.bounds[1] >= title.bounds[1] + title.bounds[3]);
        assert!(
            description.bounds[1] + description.bounds[3] <= button.bounds[1] + button.bounds[3]
        );
        let old_content = button.button_content.clone();
        let old_bounds = button.bounds;
        let generation = page.generation();
        let callback = button.on_click.unwrap();
        first.rasterize().unwrap();
        assert!(page.click(generation, callback).unwrap());
        let second = page.layout(300, 200, scale).unwrap();
        let changed = second
            .nodes
            .iter()
            .find(|node| node.test_id == "action")
            .unwrap();
        assert_ne!(
            old_content, changed.button_content,
            "child changes invalidate gesture rebinding"
        );
        assert_eq!(changed.checked, Some(true));
        assert_eq!(changed.bounds, old_bounds);
        assert!(!page.click(generation, callback).unwrap());
    }
}

#[test]
fn percentage_growth_cannot_publish_unbounded_geometry() {
    let source = crate::session::tests::source(
        "function render(){let child=h('text',{},'value');for(let i=0;i<12;i++)child=h('view',{style:{width:'16384%'}},child);return h('view',{style:{width:300}},child)}",
    );
    let mut page = crate::ViewSession::new(&source).unwrap();
    assert!(
        page.layout(300, 300, 1.0)
            .err()
            .unwrap()
            .contains("coordinate budget")
    );
}

#[test]
fn percentage_dimensions_follow_parent_content_boxes_and_scale() {
    let source = crate::session::tests::source(
        "function render(){return h('view',{style:{width:'100%',height:'100%',padding:20,borderWidth:5}},h('view',{'data-testid':'half',style:{width:'50%',height:'50%',backgroundColor:'#ff0000'}}))}",
    );
    let mut page = crate::ViewSession::new(&source).unwrap();
    for (width, height, scale) in [(300, 200, 1.0), (600, 400, 2.0), (500, 300, 1.0)] {
        let display = page.layout(width, height, scale).unwrap();
        let half = display.nodes.iter().find(|n| n.test_id == "half").unwrap();
        let expected = [
            25.0,
            25.0,
            (width as f32 / scale - 50.0) / 2.0,
            (height as f32 / scale - 50.0) / 2.0,
        ];
        for (actual, expected) in half.bounds.into_iter().zip(expected) {
            assert!((actual - expected).abs() < 0.01, "{actual} vs {expected}");
        }
    }
}

#[test]
fn percentage_max_width_wraps_text_and_min_width_overrides_a_smaller_width() {
    let source = crate::session::tests::source(
        "function render(){return h('view',{style:{width:'100%',padding:20,alignItems:'end'}},h('text',{'data-testid':'address',style:{maxWidth:'72%',wordBreak:'break-all',fontSize:16}},'2001:db8:1234:5678:90ab:cdef:1234:5678'),h('view',{'data-testid':'limited',style:{width:'10%',minWidth:'50%',maxWidth:'80%',height:10}}))}",
    );
    let mut page = crate::ViewSession::new(&source).unwrap();
    let mut heights = Vec::new();
    for width in [200, 400] {
        let display = page.layout(width, 400, 1.0).unwrap();
        let content = width as f32 - 40.0;
        let address = display
            .nodes
            .iter()
            .find(|n| n.test_id == "address")
            .unwrap();
        assert!(
            address.bounds[2] <= content * 0.72 + 0.01,
            "{:?}",
            address.bounds
        );
        assert!((address.bounds[0] + address.bounds[2] - (width as f32 - 20.0)).abs() < 0.01);
        heights.push(address.bounds[3]);
        let limited = display
            .nodes
            .iter()
            .find(|n| n.test_id == "limited")
            .unwrap();
        assert!((limited.bounds[2] - content * 0.5).abs() < 0.01);
    }
    assert!(heights[0] > heights[1]);
}

#[test]
fn automatic_textarea_height_tracks_wrapping_and_respects_limits() {
    let mut heights = Vec::new();
    for value in [
        "",
        "Hello",
        "A long sentence with several words that wraps over the available width.",
        &"More words to wrap. ".repeat(30),
    ] {
        let module = crate::session::tests::source(&format!(
            "function render(){{return h('view',{{style:{{width:180}}}},h('textarea',{{'data-testid':'editor',value:{},style:{{height:'auto',minHeight:42,maxHeight:120,fontSize:14,lineHeight:'21px',padding:10}}}}))}}",
            serde_json::to_string(value).unwrap()
        ));
        let mut page = crate::ViewSession::new(&module).unwrap();
        let frame = page.layout(240, 400, 1.0).unwrap();
        heights.push(
            frame
                .nodes
                .iter()
                .find(|n| n.test_id == "editor")
                .unwrap()
                .bounds[3],
        );
    }
    assert_eq!(heights[0], 42.0);
    assert_eq!(heights[1], 42.0);
    assert!(
        heights[2] > heights[1] && heights[2] <= 120.0,
        "{heights:?}"
    );
    assert_eq!(heights[3], 120.0);
}

#[test]
fn asymmetric_padding_controls_child_geometry_and_painted_insets() {
    let module = crate::session::tests::source(
        "function render(){return h('view',{style:{padding:10,paddingLeft:40,paddingRight:20,paddingBottom:30,backgroundColor:'#ffffff'}},h('view',{style:{flexGrow:1,backgroundColor:'#ff0000'}}))}",
    );
    for scale in [1.0, 2.0] {
        let mut page = crate::ViewSession::new(&module).unwrap();
        let width = (300.0 * scale) as u16;
        let frame = page.layout(width, (100.0 * scale) as u16, scale).unwrap();
        assert_eq!(frame.nodes[1].bounds, [40.0, 10.0, 240.0, 60.0]);
        let raster = frame.rasterize().unwrap();
        let pixel = |x: f32, y: f32| {
            let offset = (((y * scale) as usize * width as usize) + (x * scale) as usize) * 4;
            &raster.pixels.data_as_u8_slice()[offset..offset + 4]
        };
        assert_eq!(pixel(39.0, 15.0), &[255, 255, 255, 255]);
        assert_eq!(pixel(41.0, 15.0), &[255, 0, 0, 255]);
        assert_eq!(pixel(281.0, 15.0), &[255, 255, 255, 255]);
        assert_eq!(pixel(50.0, 9.0), &[255, 255, 255, 255]);
        assert_eq!(pixel(50.0, 71.0), &[255, 255, 255, 255]);
    }
}

#[test]
fn mixed_text_and_control_baselines_match_painted_glyphs() {
    for align in ["alignItems:'baseline'", "alignItems:'start'"] {
        let own = if align.contains("start") {
            "alignSelf:'baseline',"
        } else {
            ""
        };
        let module = crate::session::tests::source(&format!(
            "function render(){{return h('view',{{style:{{flexDirection:'row',{align},gap:12}}}},
                h('text',{{style:{{{own}fontSize:36,lineHeight:'40px'}}}},'100'),
                h('view',{{style:{{{own}padding:7,borderWidth:2}}}},
                    h('text',{{style:{{width:50,fontSize:18,lineHeight:'28px'}}}},'11 22 33')),
                h('button',{{style:{{{own}width:75,height:64,fontSize:13,padding:4}}}},'Go'))}}"
        ));
        for scale in [1.0, 2.0] {
            let mut page = crate::ViewSession::new(&module).unwrap();
            let frame = page
                .layout((360.0 * scale) as u16, (180.0 * scale) as u16, scale)
                .unwrap();
            let mut baselines = Vec::new();
            for size in [36.0, 18.0, 13.0] {
                let baseline = frame
                    .commands
                    .iter()
                    .find_map(|paint| match paint {
                        Paint::Text {
                            size: actual,
                            glyphs,
                            ..
                        } if (*actual - size).abs() < 0.01 => glyphs.first().map(|glyph| glyph.y),
                        _ => None,
                    })
                    .expect("painted text run");
                baselines.push(baseline);
            }
            for baseline in &baselines[1..] {
                assert!(
                    (baseline - baselines[0]).abs() <= scale,
                    "{align}, scale {scale}: {baselines:?}"
                );
            }
        }
    }
}

#[test]
fn button_labels_center_vertically_without_artificial_padding() {
    let baseline = |height| {
        let module = crate::session::tests::source(&format!(
            "function render(){{return h('button',{{style:{{width:160,height:{height},padding:0,fontSize:17}}}},'Go')}}",
        ));
        let mut page = crate::ViewSession::new(&module).unwrap();
        let frame = page.layout(200, 160, 1.0).unwrap();
        frame
            .commands
            .iter()
            .find_map(|paint| match paint {
                Paint::Text { glyphs, .. } => glyphs.first().map(|glyph| glyph.y),
                _ => None,
            })
            .unwrap()
    };
    assert!((baseline(120) - baseline(80) - 20.0).abs() < 0.01);
}

#[test]
fn layout_alignment_and_self_override_use_logical_dimensions_at_each_scale() {
    let module = crate::session::tests::source(
        "function render(){return h('view',{style:{flexDirection:'row',padding:10,alignItems:'center',justifyContent:'space-between'}},h('view',{style:{width:40,height:20}}),h('view',{style:{width:60,height:30,alignSelf:'end'}}))}",
    );
    for scale in [1.0, 2.0] {
        let mut page = crate::ViewSession::new(&module).unwrap();
        let frame = page
            .layout((300.0 * scale) as u16, (100.0 * scale) as u16, scale)
            .unwrap();
        assert_eq!(frame.nodes[1].bounds, [10.0, 40.0, 40.0, 20.0]);
        assert_eq!(frame.nodes[2].bounds, [230.0, 60.0, 60.0, 30.0]);
    }
}

#[test]
fn layout_size_limits_and_shrink_preserve_fixed_siblings() {
    let module = crate::session::tests::source(
        "function render(){return h('view',{style:{flexDirection:'row'}},h('view',{style:{width:200,height:30,minWidth:80,maxWidth:120,minHeight:40,maxHeight:50,flexShrink:1}}),h('view',{style:{width:160,height:20,flexShrink:0}}))}",
    );
    let mut page = crate::ViewSession::new(&module).unwrap();
    let narrow = page.layout(240, 100, 1.0).unwrap();
    assert_eq!(narrow.nodes[1].bounds, [0.0, 0.0, 80.0, 40.0]);
    assert_eq!(narrow.nodes[2].bounds, [80.0, 0.0, 160.0, 20.0]);
    let wide = page.layout(400, 100, 1.0).unwrap();
    assert_eq!(wide.nodes[1].bounds, [0.0, 0.0, 120.0, 40.0]);
    assert_eq!(wide.nodes[2].bounds, [120.0, 0.0, 160.0, 20.0]);
}

#[test]
fn column_alignment_respects_min_width_and_max_height() {
    let module = crate::session::tests::source(
        "function render(){return h('view',{style:{alignItems:'center',justifyContent:'center'}},h('view',{style:{width:20,height:200,minWidth:60,maxWidth:80,minHeight:40,maxHeight:50}}))}",
    );
    let mut page = crate::ViewSession::new(&module).unwrap();
    let frame = page.layout(100, 200, 1.0).unwrap();
    assert_eq!(frame.nodes[1].bounds, [20.0, 75.0, 60.0, 50.0]);
}

#[test]
fn centered_overflow_keeps_scroll_content_start_reachable() {
    let module = crate::session::tests::source(
        "function render(){return h('scroll',{style:{alignItems:'center',justifyContent:'end'}},h('view',{style:{width:200,height:180}}))}",
    );
    let mut page = crate::ViewSession::new(&module).unwrap();
    let frame = page.layout(100, 100, 1.0).unwrap();
    assert_eq!(frame.nodes[1].bounds, [0.0, 0.0, 200.0, 180.0]);
    assert!(frame.nodes[0].scroll.as_ref().unwrap().max_offset >= 80.0);
}

#[test]
fn late_images_share_layout_and_obey_fit_rounding_and_scroll_clipping() {
    use ::image::ImageEncoder;
    let mut bytes = Vec::new();
    ::image::codecs::png::PngEncoder::new(&mut bytes)
        .write_image(
            &[255, 0, 0, 255, 0, 0, 255, 255],
            2,
            1,
            ::image::ExtendedColorType::Rgba8,
        )
        .unwrap();
    let images = HashMap::from([(
        "photo".to_string(),
        crate::scene::image::Bitmap::decode(&bytes).unwrap(),
    )]);
    let source = crate::session::tests::source(
        "function render(){return h('view',{style:{backgroundColor:'#ffffff'}},h('image',{src:'photo',style:{width:100,height:100,borderRadius:20,objectFit:'contain'}}))}",
    );
    let mut page = crate::ViewSession::new(&source).unwrap();
    let pending = page.layout(100, 100, 1.0).unwrap();
    assert_eq!(pending.image_sources().collect::<Vec<_>>(), vec!["photo"]);
    let retained = pending.retained.clone();
    let placeholder = pending.rasterize().unwrap();
    assert_eq!(
        &placeholder.pixels.data_as_u8_slice()[0..4],
        &[255, 255, 255, 255]
    );
    let mut display = retained.compose(&HashMap::new()).unwrap();
    display.bind_images(&images).unwrap();
    let loaded = display.rasterize().unwrap();
    let pixel = |x: usize, y: usize| {
        &loaded.pixels.data_as_u8_slice()[(y * 100 + x) * 4..(y * 100 + x) * 4 + 4]
    };
    assert_eq!(pixel(50, 10), &[255, 255, 255, 255]);
    assert!(pixel(10, 50)[0] > 240 && pixel(10, 50)[2] < 15);
    assert!(pixel(90, 50)[2] > 240 && pixel(90, 50)[0] < 15);
    let source = crate::session::tests::source(
        "function render(){return h('scroll',{},h('view',{style:{height:150}}),h('image',{src:'photo',style:{width:100,height:100,borderRadius:30}}))}",
    );
    let mut page = crate::ViewSession::new(&source).unwrap();
    let first = page.layout(100, 100, 1.0).unwrap();
    assert_eq!(first.image_sources().count(), 0);
    let id = first.nodes[0].scroll.as_ref().unwrap().id.clone();
    let mut visible = first
        .retained
        .compose(&HashMap::from([(id, 150.)]))
        .unwrap();
    assert_eq!(visible.image_sources().count(), 1);
    visible.bind_images(&images).unwrap();
    let frame = visible.rasterize().unwrap();
    assert_eq!(&frame.pixels.data_as_u8_slice()[..4], &[246, 247, 251, 255]);
    assert_ne!(
        &frame.pixels.data_as_u8_slice()[(50 * 100 + 50) * 4..(50 * 100 + 50) * 4 + 3],
        &[246, 247, 251]
    );
}
#[test]
fn object_position_aligns_a_contained_image() {
    use ::image::ImageEncoder;
    let mut bytes = Vec::new();
    ::image::codecs::png::PngEncoder::new(&mut bytes)
        .write_image(
            &[0, 0, 255, 255, 0, 0, 255, 255],
            2,
            1,
            ::image::ExtendedColorType::Rgba8,
        )
        .unwrap();
    let images = HashMap::from([(
        "photo".to_string(),
        crate::scene::image::Bitmap::decode(&bytes).unwrap(),
    )]);
    let source = crate::session::tests::source(
        "function render(){return h('view',{style:{backgroundColor:'#ffffff'}},h('image',{src:'photo',style:{width:100,height:100,objectFit:'contain',objectPosition:'bottom'}}))}",
    );
    let mut page = crate::ViewSession::new(&source).unwrap();
    let mut display = page
        .layout(100, 100, 1.0)
        .unwrap()
        .retained
        .compose(&HashMap::new())
        .unwrap();
    display.bind_images(&images).unwrap();
    let frame = display.rasterize().unwrap();
    let pixel =
        |y: usize| &frame.pixels.data_as_u8_slice()[(y * 100 + 50) * 4..(y * 100 + 50) * 4 + 4];
    assert_eq!(pixel(25), &[255, 255, 255, 255]);
    assert_eq!(pixel(75), &[0, 0, 255, 255]);
}

#[test]
fn node_identity_tracks_keyed_ancestry_and_tag_not_callback_or_label() {
    let mut renderer = Renderer::default();
    let mut records = vec![
        node(0, None, "root", &[]),
        node(3, Some(0), "save", &[(8, json!(1))]),
    ];
    let initial = renderer.layout(&records, 200, 200, 1.0).unwrap();
    let id = initial.nodes[1].identity.clone();
    records[1].fields = vec![(8, json!(99))].into();
    records[1].text = "Saved".into();
    records.insert(1, node(0, Some(0), "new", &[(1, json!(10))]));
    let reordered = renderer.layout(&records, 200, 200, 1.0).unwrap();
    assert_eq!(reordered.nodes[2].identity, id);
    records[2].tag = 2;
    assert_ne!(
        renderer.layout(&records, 200, 200, 1.0).unwrap().nodes[2].identity,
        id
    );
    records[2].tag = 3;
    records[0].key = "other-page".into();
    assert_ne!(
        renderer.layout(&records, 200, 200, 1.0).unwrap().nodes[2].identity,
        id
    );
}

#[test]
fn keyed_scroll_identity_survives_sibling_insertion_and_content_shrink() {
    let mut renderer = Renderer::default();
    let mut records = page();
    let initial = renderer.layout(&records, 100, 100, 1.0).unwrap();
    let id = initial.nodes[2].scroll.as_ref().unwrap().id.clone();
    records.insert(1, node(0, Some(0), "inserted", &[(1, json!(5))]));
    records[4].parent = Some(3);
    records[5].parent = Some(3);
    let frame = renderer
        .layout_scrolled(
            &records,
            100,
            100,
            1.0,
            &HashMap::from([(id.clone(), 40.0)]),
        )
        .unwrap();
    assert_eq!(frame.nodes[3].scroll.as_ref().unwrap().id, id);
    assert_eq!(frame.nodes[3].scroll.as_ref().unwrap().offset, 40.0);
    records.remove(5);
    let frame = renderer
        .layout_scrolled(&records, 100, 100, 1.0, &HashMap::from([(id, 40.0)]))
        .unwrap();
    assert_eq!(frame.nodes[3].scroll.as_ref().unwrap().offset, 0.0);
}

#[test]
fn a_growing_scroll_child_keeps_its_content_and_scrolls_instead_of_squeezing() {
    // A form page: the content fills the scroll, its centred block grows, a card follows. A
    // viewport shorter than the content (a soft keyboard up) scrolls it; nothing overlaps.
    let module = crate::session::tests::source(
        "function render(){return h('scroll',{style:{height:100}},h('view',{style:{flexGrow:1}},h('view',{style:{flexGrow:1,justifyContent:'center'}},h('view',{style:{height:120}})),h('view',{style:{height:40}})))}",
    );
    let mut page = crate::ViewSession::new(&module).unwrap();
    let frame = page.layout(100, 100, 1.0).unwrap();
    assert_eq!(
        frame.nodes[1].bounds,
        [0.0, 0.0, 100.0, 160.0],
        "content keeps its height"
    );
    assert_eq!(
        frame.nodes[2].bounds,
        [0.0, 0.0, 100.0, 120.0],
        "the block keeps its own"
    );
    assert_eq!(
        frame.nodes[4].bounds,
        [0.0, 120.0, 100.0, 40.0],
        "the card follows it"
    );
    assert_eq!(frame.nodes[0].scroll.as_ref().unwrap().max_offset, 60.0);
    // Short content still fills the viewport and centres in it.
    let module = crate::session::tests::source(
        "function render(){return h('scroll',{style:{height:100}},h('view',{style:{flexGrow:1}},h('view',{style:{flexGrow:1,justifyContent:'center'}},h('view',{style:{height:20}})),h('view',{style:{height:10}})))}",
    );
    let mut page = crate::ViewSession::new(&module).unwrap();
    let frame = page.layout(100, 100, 1.0).unwrap();
    assert_eq!(frame.nodes[1].bounds, [0.0, 0.0, 100.0, 100.0]);
    assert_eq!(frame.nodes[3].bounds, [0.0, 35.0, 100.0, 20.0]);
    // A scroll inside that growing box runs to its content too, and the outer scroll scrolls;
    // `shrink min-h-0` on the box bounds it to the viewport again, and the inner one scrolls.
    let nested = |bounded: &str| {
        crate::session::tests::source(&format!(
            "function render(){{return h('scroll',{{style:{{height:100}}}},h('view',{{style:{{flexGrow:1{bounded}}}}},h('scroll',{{style:{{flexGrow:1}}}},h('view',{{style:{{height:1000}}}}))))}}"
        ))
    };
    let mut page = crate::ViewSession::new(&nested("")).unwrap();
    let frame = page.layout(100, 100, 1.0).unwrap();
    assert_eq!(frame.nodes[2].bounds[3], 1000.0);
    assert_eq!(frame.nodes[0].scroll.as_ref().unwrap().max_offset, 900.0);
    let mut page = crate::ViewSession::new(&nested(",flexShrink:1,minHeight:0")).unwrap();
    let frame = page.layout(100, 100, 1.0).unwrap();
    assert_eq!(frame.nodes[2].bounds[3], 100.0);
    assert_eq!(frame.nodes[2].scroll.as_ref().unwrap().max_offset, 900.0);
}

#[test]
fn growing_ancestors_reserve_a_bounded_scroll_viewport() {
    let records = vec![
        node(0, None, "root", &[]),
        node(0, Some(0), "header", &[(1, json!(20))]),
        node(0, Some(0), "row", &[(103, json!("row")), (7, json!(1))]),
        node(0, Some(2), "content", &[(7, json!(1))]),
        node(0, Some(3), "tabs", &[(1, json!(20))]),
        node(5, Some(3), "feed", &[(7, json!(1))]),
        node(0, Some(5), "items", &[(1, json!(1000))]),
    ];
    let frame = Renderer::default().layout(&records, 100, 100, 1.0).unwrap();
    assert_eq!(frame.nodes[5].bounds, [0.0, 40.0, 100.0, 60.0]);
    assert_eq!(frame.nodes[5].scroll.as_ref().unwrap().max_offset, 940.0);
}

#[test]
fn a_picture_larger_than_its_box_lengthens_no_scroll() {
    use crate::protocol::{field, tag};
    let max_offset = |width: u32, axis: &str| {
        let records = vec![
            node(
                tag::SCROLL,
                None,
                "scroll",
                &[(field::SCROLL_AXIS, json!(axis))],
            ),
            node(tag::VIEW, Some(0), "card", &[]),
            node(
                tag::IMAGE,
                Some(1),
                "logo",
                &[
                    (field::IMAGE_SRC, json!("logo")),
                    (field::WIDTH, json!(width)),
                    (field::HEIGHT, json!(64)),
                ],
            ),
        ];
        let mut renderer = Renderer::default();
        renderer.natural.insert("logo".into(), [1024.0; 2]);
        let frame = renderer.layout(&records, 100, 100, 1.0).unwrap();
        assert_eq!(frame.nodes[2].bounds[2..], [width as f32, 64.0]);
        frame.nodes[0].scroll.as_ref().unwrap().max_offset
    };
    assert_eq!(max_offset(64, "vertical"), 0.0);
    assert_eq!(max_offset(64, "horizontal"), 0.0);
    assert_eq!(
        max_offset(150, "horizontal"),
        50.0,
        "its own box still does"
    );
}

#[test]
fn text_a_field_scrolls_or_cuts_itself_lengthens_no_scroll_around_it() {
    let text = "a long line of words ".repeat(60);
    for (field, axis) in [
        (
            format!("h('textarea',{{value:{text:?},style:{{width:80,height:60}}}})"),
            "overflowY",
        ),
        (
            format!("h('input',{{value:{text:?},style:{{width:80,height:40}}}})"),
            "overflowX",
        ),
        (
            format!(
                "h('select',{{value:'a','aria-label':'Plan',options:[{{value:'a',label:{text:?}}}],style:{{width:80,height:40}}}})"
            ),
            "overflowX",
        ),
    ] {
        let module = crate::session::tests::source(&format!(
            "function render(){{return h('scroll',{{style:{{{axis}:'auto'}}}},h('view',{{}},{field}))}}"
        ));
        let mut page = crate::ViewSession::new(&module).unwrap();
        let frame = page.layout(100, 100, 1.0).unwrap();
        assert_eq!(frame.nodes[2].bounds[2], 80.0, "{field}");
        let scroll = frame.nodes[0].scroll.as_ref().unwrap();
        let across = matches!(scroll.axis, crate::scene::node::ScrollAxis::Horizontal);
        assert_eq!(across, axis == "overflowX", "{field}");
        assert_eq!(scroll.max_offset, 0.0, "{field}");
    }
}

mod box_model {
    use crate::layout::style::SafeArea;
    use crate::protocol::{field, tag};
    use crate::scene::test_prelude::*;

    fn bounds(records: &[Record], width: u16, height: u16) -> Vec<[f32; 4]> {
        Renderer::default()
            .layout(records, width, height, 1.0)
            .unwrap()
            .nodes
            .iter()
            .map(|node| node.bounds)
            .collect()
    }

    #[test]
    fn margins_offset_siblings_and_auto_margins_center() {
        let records = vec![
            node(tag::VIEW, None, "root", &[]),
            node(
                tag::VIEW,
                Some(0),
                "a",
                &[
                    (field::HEIGHT, json!(10)),
                    (field::MARGIN_TOP, json!(8)),
                    (field::MARGIN_LEFT, json!(4)),
                ],
            ),
            node(
                tag::VIEW,
                Some(0),
                "b",
                &[
                    (field::HEIGHT, json!(10)),
                    (field::WIDTH, json!(50)),
                    (field::MARGIN_LEFT, json!("auto")),
                    (field::MARGIN_RIGHT, json!("auto")),
                ],
            ),
            node(
                tag::VIEW,
                Some(0),
                "c",
                &[(field::HEIGHT, json!(10)), (field::MARGIN_TOP, json!(-4))],
            ),
        ];
        let b = bounds(&records, 200, 200);
        assert_eq!(b[1], [4.0, 8.0, 196.0, 10.0]);
        assert_eq!(b[2], [75.0, 18.0, 50.0, 10.0]);
        assert_eq!(
            b[3][1], 24.0,
            "negative margins overlap the previous sibling"
        );
    }

    #[test]
    fn absolute_children_take_insets_from_their_parent_and_leave_flow() {
        let records = vec![
            node(tag::VIEW, None, "root", &[(field::PADDING, json!(10))]),
            node(tag::VIEW, Some(0), "flow", &[(field::HEIGHT, json!(30))]),
            node(
                tag::VIEW,
                Some(0),
                "overlay",
                &[
                    (field::POSITION, json!("absolute")),
                    (field::INSET_TOP, json!(0)),
                    (field::INSET_RIGHT, json!(0)),
                    (field::INSET_BOTTOM, json!(0)),
                    (field::INSET_LEFT, json!("50%")),
                ],
            ),
            node(tag::VIEW, Some(0), "next", &[(field::HEIGHT, json!(30))]),
        ];
        let b = bounds(&records, 200, 100);
        assert_eq!(b[2], [100.0, 0.0, 100.0, 100.0]);
        assert_eq!(b[3][1], 40.0, "the absolute child takes no space in flow");
    }

    #[test]
    fn absolute_inset_image_covers_its_parent() {
        let cover = |id: &'static str, insets: &[(usize, serde_json::Value)]| {
            let mut fields = vec![
                (field::POSITION, json!("absolute")),
                (field::IMAGE_FIT, json!("cover")),
                (field::IMAGE_SRC, json!("bg.png")),
            ];
            fields.extend_from_slice(insets);
            node(tag::IMAGE, Some(0), id, &fields)
        };
        let all = [
            (field::INSET_TOP, json!(0)),
            (field::INSET_RIGHT, json!(0)),
            (field::INSET_BOTTOM, json!(0)),
            (field::INSET_LEFT, json!(0)),
        ];
        let records = vec![
            node(tag::VIEW, None, "root", &[]),
            cover("background", &all),
            cover("corner", &all[..1]),
            node(tag::VIEW, Some(0), "flow", &[(field::HEIGHT, json!(30))]),
        ];
        let b = bounds(&records, 360, 640);
        assert_eq!(b[1], [0.0, 0.0, 360.0, 640.0]);
        assert_eq!(
            b[2][2..],
            [0.0, 0.0],
            "one inset leaves its picture's size, none yet"
        );
        assert_eq!(b[3][1], 0.0, "absolute images leave flow");
    }

    #[test]
    fn z_index_reorders_paint_and_hits_among_siblings_only() {
        let records = vec![
            node(tag::VIEW, None, "root", &[(field::DISPLAY, json!("grid"))]),
            node(
                tag::BUTTON,
                Some(0),
                "front",
                &[
                    (field::ON_CLICK, json!(1)),
                    (field::Z_INDEX, json!(2)),
                    (field::GRID_COLUMN, json!("1")),
                    (field::GRID_ROW, json!("1")),
                ],
            ),
            node(
                tag::BUTTON,
                Some(0),
                "back",
                &[
                    (field::ON_CLICK, json!(2)),
                    (field::GRID_COLUMN, json!("1")),
                    (field::GRID_ROW, json!("1")),
                ],
            ),
        ];
        let display = Renderer::default().layout(&records, 100, 100, 1.0).unwrap();
        assert!(display.nodes[1].order > display.nodes[2].order);
        let frame = crate::interaction::frame::PresentedFrame::new(
            crate::session::lifecycle::CommitTicket::new(1),
            1.0,
            display.nodes,
        );
        assert_eq!(
            frame.hit([10.0, 10.0]),
            Some(1),
            "the raised sibling receives the tap"
        );
    }

    #[test]
    fn overflow_hidden_clips_children_and_their_visible_bounds() {
        let records = vec![
            node(tag::VIEW, None, "root", &[]),
            node(
                tag::VIEW,
                Some(0),
                "box",
                &[
                    (field::HEIGHT, json!(40)),
                    (field::OVERFLOW, json!("hidden")),
                    (field::RADIUS, json!(8)),
                ],
            ),
            node(
                tag::VIEW,
                Some(1),
                "tall",
                &[(field::HEIGHT, json!(100)), (field::SHRINK, json!(0))],
            ),
        ];
        let display = Renderer::default().layout(&records, 100, 200, 1.0).unwrap();
        assert!(display.nodes[1].clips_children);
        assert_eq!(display.nodes[2].visible_bounds[3], 40.0);
        assert!(
            !display.nodes[2].clips.is_empty(),
            "rounded clip masks the child"
        );
    }

    #[test]
    fn axis_gaps_distribution_and_content_sizing_keywords() {
        let item = |key| {
            node(
                tag::VIEW,
                Some(0),
                key,
                &[(field::WIDTH, json!(20)), (field::HEIGHT, json!(10))],
            )
        };
        let row = |justify: &str| {
            vec![
                node(
                    tag::VIEW,
                    None,
                    "root",
                    &[
                        (field::FLEX_DIRECTION, json!("row")),
                        (field::JUSTIFY, json!(justify)),
                        (field::COLUMN_GAP, json!(4)),
                        (field::ROW_GAP, json!(30)),
                    ],
                ),
                item("a"),
                item("b"),
            ]
        };
        assert_eq!(
            bounds(&row("start"), 100, 50)[2][0],
            24.0,
            "columnGap separates row items"
        );
        assert_eq!(bounds(&row("around"), 100, 50)[1][0], 14.0);
        assert_eq!(
            bounds(&row("evenly"), 100, 50)[1][0],
            19.0,
            "space-evenly, pixel rounded"
        );
        let mut text = node(
            tag::TEXT,
            Some(0),
            "label",
            &[(field::WIDTH_KEYWORD, json!("fit-content"))],
        );
        text.text = "Hi".into();
        let records = vec![node(tag::VIEW, None, "root", &[]), text];
        assert!(
            bounds(&records, 300, 50)[1][2] < 50.0,
            "fit-content does not stretch"
        );
    }

    #[test]
    fn page_roots_fill_the_viewport_inside_the_safe_area_and_avoid_the_keyboard() {
        let records = vec![
            node(tag::PAGE, None, "page", &[(field::PADDING, json!(4))]),
            node(tag::SCROLL, Some(0), "content", &[]),
            node(tag::VIEW, Some(1), "row", &[(field::HEIGHT, json!(20))]),
        ];
        let mut renderer = Renderer {
            safe_area: SafeArea {
                insets: [24.0, 0.0, 16.0, 8.0],
                keyboard: 100.0,
            },
            ..Default::default()
        };
        let display = renderer.layout(&records, 200, 400, 1.0).unwrap();
        assert_eq!(display.nodes[0].bounds, [0.0, 0.0, 200.0, 400.0]);
        assert_eq!(
            display.nodes[1].bounds,
            [12.0, 28.0, 184.0, 268.0],
            "the scroll fills what the page leaves"
        );
        assert!(
            crate::protocol::decode_strict(
                json!([0, -1, "", "", "", 0, 20, 0, "", "", "", 0])
                    .as_array()
                    .unwrap()
            )
            .is_err(),
            "page must be the root"
        );
    }

    #[test]
    fn a_page_bottom_scroll_runs_under_the_bottom_bars_and_its_end_clears_them() {
        let records = |trailing: bool| {
            let mut records = vec![
                node(tag::PAGE, None, "page", &[]),
                node(tag::SCROLL, Some(0), "content", &[]),
                node(tag::VIEW, Some(1), "rows", &[(field::HEIGHT, json!(600))]),
            ];
            if trailing {
                records.push(node(
                    tag::VIEW,
                    Some(0),
                    "footer",
                    &[(field::HEIGHT, json!(40))],
                ));
            }
            records
        };
        let layout = |records: &[crate::protocol::Record], keyboard: f32| {
            let mut renderer = Renderer {
                safe_area: SafeArea {
                    insets: [24.0, 0.0, 80.0, 0.0],
                    keyboard,
                },
                ..Default::default()
            };
            renderer.layout(records, 200, 400, 1.0).unwrap()
        };
        let display = layout(&records(false), 0.0);
        assert_eq!(
            display.nodes[1].bounds,
            [0.0, 24.0, 200.0, 376.0],
            "down to the bottom edge"
        );
        let scroll = display.nodes[1].scroll.as_ref().unwrap();
        assert_eq!(
            scroll.max_offset,
            600.0 + 80.0 - 376.0,
            "the last row scrolls clear of the bars"
        );
        let display = layout(&records(false), 300.0);
        assert_eq!(
            display.nodes[1].bounds,
            [0.0, 24.0, 200.0, 76.0],
            "a taller keyboard still ends it"
        );
        let display = layout(&records(true), 0.0);
        assert_eq!(
            display.nodes[1].bounds[3],
            400.0 - 24.0 - 80.0 - 40.0,
            "content below it keeps the inset"
        );
    }

    #[test]
    fn a_wrapped_page_bottom_scroll_still_runs_under_the_bottom_bars() {
        let records = |toolbar: bool| {
            let mut records = vec![
                node(tag::PAGE, None, "page", &[]),
                node(tag::VIEW, Some(0), "wrap", &[(field::GROW, json!(1))]),
                node(tag::SCROLL, Some(1), "content", &[(field::GROW, json!(1))]),
                node(tag::VIEW, Some(2), "rows", &[(field::HEIGHT, json!(600))]),
                node(
                    tag::VIEW,
                    Some(1),
                    "fab",
                    &[(field::POSITION, json!("absolute"))],
                ),
                node(tag::VIEW, Some(0), "sheet", &[(field::TOP_LAYER, json!(1))]),
            ];
            if toolbar {
                records.push(node(
                    tag::VIEW,
                    Some(1),
                    "toolbar",
                    &[(field::HEIGHT, json!(40))],
                ));
            }
            records
        };
        let layout = |records: &[crate::protocol::Record]| {
            let mut renderer = Renderer {
                safe_area: SafeArea {
                    insets: [24.0, 0.0, 80.0, 0.0],
                    keyboard: 0.0,
                },
                ..Default::default()
            };
            renderer.layout(records, 200, 400, 1.0).unwrap()
        };
        let plain = records(false);
        let display = layout(&plain);
        assert_eq!(
            display.nodes[2].bounds,
            [0.0, 24.0, 200.0, 376.0],
            "through the wrapper, past the top layer, down to the bottom edge"
        );
        assert_eq!(
            display.nodes[2].scroll.as_ref().unwrap().max_offset,
            600.0 + 80.0 - 376.0,
            "the last row scrolls clear of the bars"
        );
        assert_eq!(crate::layout::style::page_bottom_wrapper_hint(&plain), None);
        let crowded = records(true);
        let display = layout(&crowded);
        assert_eq!(
            display.nodes[2].bounds[3],
            400.0 - 24.0 - 80.0 - 40.0,
            "beside other in-flow content it stops above the bars"
        );
        let hint = crate::layout::style::page_bottom_wrapper_hint(&crowded).unwrap();
        assert!(
            hint.starts_with("VIEW_LAYOUT: <scroll key=\"content\">"),
            "{hint}"
        );
    }
}

#[path = "tests/display.rs"]
mod display;

#[path = "tests/flex_text.rs"]
mod flex_text;

#[path = "tests/grid.rs"]
mod grid;

#[path = "tests/rtl.rs"]
mod rtl;

#[path = "tests/sticky.rs"]
mod sticky;

#[path = "tests/wrap_by_word.rs"]
mod wrap_by_word;

#[path = "tests/wrapped_row.rs"]
mod wrapped_row;

/// `aspect-square w-full max-w-60` in an auto-height column: the column is the box's height,
/// not its unclamped width (native items do not shrink by default).
#[test]
fn an_aspect_ratio_box_capped_by_max_width_sizes_its_auto_height_parent() {
    let source = crate::session::tests::source(
        "function render(){return h('view',{style:{width:327}},h('view',{'data-testid':'wrap'},h('view',{'data-testid':'dial',style:{width:'100%',maxWidth:240,aspectRatio:1,marginLeft:'auto',marginRight:'auto'}})),h('text',{'data-testid':'after'},'Below'))}",
    );
    let display = crate::ViewSession::new(&source)
        .unwrap()
        .layout(400, 800, 1.0)
        .unwrap();
    let bounds = |id: &str| {
        display
            .nodes
            .iter()
            .find(|n| n.test_id == id)
            .unwrap()
            .bounds
    };
    assert_eq!(bounds("dial")[2..], [240.0, 240.0]);
    assert_eq!(bounds("wrap")[3], 240.0);
    assert_eq!(
        bounds("after")[1],
        240.0,
        "the next sibling starts right below"
    );
}

/// A shrinking text item in a centered row wraps inside it: its automatic minimum is its
/// longest word, as in CSS, with or without `min-w-0`.
#[test]
fn long_text_in_a_centered_row_wraps_when_it_may_shrink() {
    for text_style in ["flexShrink:1", "minWidth:0,flexShrink:1,textAlign:'center'"] {
        let source = crate::session::tests::source(&format!(
            "function render(){{return h('view',{{style:{{width:300}}}},h('view',{{style:{{flexDirection:'row',justifyContent:'center',alignItems:'flex-start',gap:6,paddingLeft:12,paddingRight:12}}}},h('view',{{style:{{width:13,height:13}}}}),h('text',{{'data-testid':'t',style:{{fontSize:12,{text_style}}}}},'Keep this screen open while we measure. You can cancel at any time.')))}}"
        ));
        let display = crate::ViewSession::new(&source)
            .unwrap()
            .layout(400, 400, 1.0)
            .unwrap();
        let [x, _, width, height] = display
            .nodes
            .iter()
            .find(|n| n.test_id == "t")
            .unwrap()
            .bounds;
        assert!(
            x + width <= 288.0 + 0.5,
            "{text_style}: {x} + {width} overflows the row"
        );
        assert!(
            height > 15.0,
            "{text_style}: wrapped onto more lines ({height})"
        );
    }
}

#[test]
fn row_items_never_shrink_below_their_min_content_width() {
    // A segmented control (equal `grow basis-0` segments) beside long text in a narrow row.
    let source = crate::session::tests::source(
        "function render(){const seg=l=>h('button',{'data-testid':l,onClick(){},style:{flexGrow:1,flexBasis:0,paddingLeft:8,paddingRight:8}},h('text',{'data-testid':l+'-t'},l));return h('view',{style:{flexDirection:'row',width:200,gap:8}},h('text',{'data-testid':'long'},'A long label that wants room'),h('view',{style:{flexDirection:'row'},'data-testid':'seg'},seg('All'),seg('Active'),seg('Completed')),h('image',{src:'x.png',alt:'',style:{width:40,height:40}}))}",
    );
    let mut page = crate::ViewSession::new(&source).unwrap();
    let display = page.layout(400, 200, 1.0).unwrap();
    let bounds = |id: &str| {
        display
            .nodes
            .iter()
            .find(|node| node.test_id == id)
            .unwrap()
            .bounds
    };
    for label in ["All", "Active", "Completed"] {
        let (segment, text) = (bounds(label), bounds(&format!("{label}-t")));
        assert!(
            segment[2] >= text[2] + 16.0 - 0.5,
            "{label}: segment {segment:?} holds its label {text:?}"
        );
    }
    // The long text wraps down to its longest word; the image keeps its set width.
    assert!(bounds("long")[2] < 200.0);
    let image = display
        .nodes
        .iter()
        .find(|node| node.tag == "image")
        .unwrap();
    assert_eq!(image.bounds[2], 40.0);
}

#[test]
fn a_word_is_cut_in_a_row_only_where_its_style_lets_the_box_shrink() {
    // Beside a box that does not shrink, 20 px are left: more than a letter, less than a word.
    let measure = |tag: &str, content: &str, style: &str| {
        let source = crate::session::tests::source(&format!(
            "function render(){{const text={content:?};return h('view',{{style:{{flexDirection:'row',width:300,alignItems:'flex-start'}}}},h('{tag}',{{'data-testid':'it',style:{{fontSize:16,{style}}},...('{tag}'==='text'?{{}}:{{value:text,'aria-label':'Note'}})}},'{tag}'==='text'?text:undefined),h('view',{{style:{{width:280,height:10,flexShrink:0}}}}))}}"
        ));
        let mut page = crate::ViewSession::new(&source).unwrap();
        let display = page.layout(400, 800, 1.0).unwrap();
        let it = display.nodes.iter().find(|node| node.test_id == "it");
        it.unwrap().bounds
    };
    let word = "Internationalization";
    let whole = measure("text", word, "flexShrink:0");
    for style in ["", "overflowWrap:'break-word'"] {
        assert_eq!(
            measure("text", word, style),
            whole,
            "{style}: the whole word"
        );
    }
    for style in [
        "overflowWrap:'anywhere'",
        "wordBreak:'break-all'",
        "overflowWrap:'break-word',minWidth:0",
    ] {
        let cut = measure("text", word, style);
        assert_eq!(cut[2], 20.0, "{style}: as narrow as the row leaves it");
        assert!(cut[3] > whole[3] * 5.0, "{style}: cut into lines, {cut:?}");
    }
    // With `lineClamp`, the lines shown at the longest word's width count, not a word a line.
    let clamped = measure("text", "To an Internationalization", "lineClamp:2");
    assert_eq!(clamped[2], whole[2]);

    // Chinese breaks between its characters, an address at its own places, whatever the style.
    let address = "support@example.com";
    let full = measure("text", address, "flexShrink:0")[2];
    let normal = measure("text", address, "")[2];
    assert!(normal > 20.0 && normal < full, "{normal} of {full}");
    for (style, narrowest) in [
        ("", normal),
        ("overflowWrap:'break-word'", normal),
        ("overflowWrap:'anywhere'", 20.0),
        ("wordBreak:'break-all'", 20.0),
    ] {
        assert_eq!(
            measure("text", "请在开始之前仔细阅读", style)[2],
            20.0,
            "{style}"
        );
        assert_eq!(measure("text", address, style)[2], narrowest, "{style}");
    }

    // An editor is as narrow as the row leaves it, whatever is typed in it.
    for style in ["", "overflowWrap:'normal'"] {
        assert_eq!(
            measure("textarea", word, &format!("padding:0,{style}"))[2],
            20.0,
            "{style}"
        );
    }
}

#[test]
fn a_shrink_to_fit_row_is_as_wide_as_its_grow_basis_0_text() {
    // A notice bubble: a row (icon, then `grow basis-0` text) in a column that
    // sizes its children to their content. As on the Web, the row takes the
    // text's max-content width; the text must not collapse to a word a line.
    let source = crate::session::tests::source(
        "function render(){return h('view',{style:{width:300,alignItems:'flex-start'}},h('view',{'data-testid':'row',style:{flexDirection:'row',gap:8,paddingLeft:12,paddingRight:12}},h('view',{style:{width:16,height:16}}),h('text',{'data-testid':'text',style:{flexGrow:1,flexBasis:0,minWidth:0}},'I could not get your message through.')))}",
    );
    let mut page = crate::ViewSession::new(&source).unwrap();
    let display = page.layout(400, 400, 1.0).unwrap();
    let bounds = |id: &str| {
        display
            .nodes
            .iter()
            .find(|node| node.test_id == id)
            .unwrap()
            .bounds
    };
    let (row, text) = (bounds("row"), bounds("text"));
    // Wider than one word plus the icon: the text has room for several words.
    assert!(text[2] > 150.0, "text {text:?} in row {row:?}");
    // The row holds its text: nothing spills past its padding.
    assert!(
        text[0] + text[2] <= row[0] + row[2] - 12.0 + 0.5,
        "text {text:?} spills out of row {row:?}"
    );
}

mod bleed {
    use crate::layout::style::SafeArea;
    use crate::protocol::{field, tag};
    use crate::scene::test_prelude::*;

    #[test]
    fn a_left_bar_insets_the_scroll_and_fixed_controls_but_allows_horizontal_bleed() {
        let records = vec![
            node(tag::PAGE, None, "page", &[]),
            node(
                tag::VIEW,
                Some(0),
                "cover",
                &[
                    (field::BLEED, json!("horizontal")),
                    (field::HEIGHT, json!(40)),
                ],
            ),
            node(tag::SCROLL, Some(0), "content", &[]),
            node(tag::VIEW, Some(2), "row", &[(field::HEIGHT, json!(800))]),
            node(
                tag::VIEW,
                Some(0),
                "control",
                &[
                    (field::POSITION, json!("fixed")),
                    (field::INSET_INLINE_START, json!(8)),
                    (field::INSET_TOP, json!(8)),
                    (field::WIDTH, json!(48)),
                    (field::HEIGHT, json!(48)),
                ],
            ),
        ];
        let mut renderer = Renderer {
            safe_area: SafeArea {
                insets: [0.0, 0.0, 0.0, 88.0],
                keyboard: 0.0,
            },
            ..Default::default()
        };
        let display = renderer.layout(&records, 1000, 600, 1.0).unwrap();
        assert_eq!(display.nodes[1].bounds, [0.0, 0.0, 1000.0, 40.0]);
        assert_eq!(display.nodes[2].bounds, [88.0, 40.0, 912.0, 560.0]);
        assert_eq!(display.nodes[2].scroll.as_ref().unwrap().max_offset, 240.0);
        assert_eq!(display.nodes[4].bounds, [96.0, 8.0, 48.0, 48.0]);
    }

    #[test]
    fn bleed_direct_page_children_extend_to_physical_edges() {
        let records = vec![
            node(tag::PAGE, None, "page", &[]),
            node(
                tag::IMAGE,
                Some(0),
                "hero",
                &[
                    (field::IMAGE_SRC, json!("cover.png")),
                    (field::BLEED, json!("all")),
                    (field::GROW, json!(1)),
                ],
            ),
            node(
                tag::VIEW,
                Some(0),
                "fab",
                &[
                    (field::POSITION, json!("fixed")),
                    (field::INSET_BOTTOM, json!(16)),
                    (field::INSET_INLINE_END, json!(16)),
                    (field::WIDTH, json!(48)),
                    (field::HEIGHT, json!(48)),
                ],
            ),
        ];
        let mut renderer = Renderer {
            safe_area: SafeArea {
                insets: [44.0, 16.0, 34.0, 16.0],
                keyboard: 0.0,
            },
            ..Default::default()
        };
        let display = renderer.layout(&records, 400, 800, 1.0).unwrap();
        assert_eq!(
            display.nodes[1].bounds,
            [0.0, 0.0, 400.0, 800.0],
            "bleed child spans physical viewport beneath bars and side insets"
        );
        assert_eq!(
            display.nodes[2].bounds,
            [
                400.0 - 16.0 - 16.0 - 48.0,
                800.0 - 34.0 - 16.0 - 48.0,
                48.0,
                48.0
            ],
            "non-bleed fixed control stays inside safe insets"
        );
    }

    #[test]
    fn bleed_reaches_only_the_page_edges_its_child_touches() {
        let records = vec![
            node(tag::PAGE, None, "page", &[]),
            node(tag::VIEW, Some(0), "header", &[(field::HEIGHT, json!(40))]),
            node(
                tag::VIEW,
                Some(0),
                "band",
                &[(field::BLEED, json!("all")), (field::HEIGHT, json!(100))],
            ),
            node(tag::VIEW, Some(0), "footer", &[(field::HEIGHT, json!(40))]),
        ];
        let mut renderer = Renderer {
            safe_area: SafeArea {
                insets: [44.0, 16.0, 34.0, 16.0],
                keyboard: 0.0,
            },
            ..Default::default()
        };
        let display = renderer.layout(&records, 400, 800, 1.0).unwrap();
        assert_eq!(
            display.nodes[2].bounds,
            [0.0, 44.0 + 40.0, 400.0, 100.0],
            "a middle child bleeds sideways but neither overlaps its siblings nor shifts them"
        );
        assert_eq!(display.nodes[3].bounds[1], 44.0 + 40.0 + 100.0);
    }

    #[test]
    fn a_child_filling_a_scroll_at_a_fractional_position_ends_on_its_last_row() {
        // An 80 pt gap and a half-point grabber put the scroll at 80.5; its last child once
        // landed a point past the scroll's clip.
        let records = vec![
            node(tag::VIEW, None, "page", &[]),
            node(tag::VIEW, Some(0), "gap", &[(field::HEIGHT, json!(80))]),
            node(tag::VIEW, Some(0), "panel", &[(field::GROW, json!(1))]),
            node(
                tag::VIEW,
                Some(2),
                "grabber",
                &[(field::HEIGHT, json!(0.5))],
            ),
            node(
                tag::SCROLL,
                Some(2),
                "body",
                &[(field::GROW, json!(1)), (field::MIN_HEIGHT, json!(0))],
            ),
            node(
                tag::VIEW,
                Some(4),
                "aside",
                &[(field::HEIGHT_PERCENT, json!(100))],
            ),
            node(
                tag::VIEW,
                Some(5),
                "list",
                &[(field::GROW, json!(1)), (field::MIN_HEIGHT, json!(0))],
            ),
            node(
                tag::BUTTON,
                Some(5),
                "field",
                &[(field::HEIGHT, json!(67)), (field::ON_CLICK, json!(1))],
            ),
        ];
        let display = Renderer::default().layout(&records, 200, 852, 1.0).unwrap();
        let bottom = |index: usize| display.nodes[index].bounds[1] + display.nodes[index].bounds[3];
        assert_eq!(
            display.nodes[4].scroll.as_ref().unwrap().max_offset,
            0.0,
            "it does not scroll"
        );
        assert_eq!(bottom(5), bottom(4), "the aside fills the scroll");
        assert_eq!(
            bottom(7),
            bottom(4),
            "the field's last row is inside the clip"
        );
        let frame = crate::interaction::frame::PresentedFrame::new(
            crate::session::lifecycle::CommitTicket::new(1),
            1.0,
            display.nodes.clone(),
        );
        assert_eq!(
            frame.hit([100.0, bottom(7) - 0.5]),
            Some(7),
            "a touch on its last row lands on it"
        );
    }
}
