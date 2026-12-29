/// A box flattened to nothing keeps its padding, so a percentage of its content is zero, not less.
#[test]
fn a_full_size_child_of_a_box_flatter_than_its_padding_has_no_size() {
    for (axis, side, other, index) in [
        ("row", "height", "width", 3),
        ("column", "width", "height", 2),
    ] {
        for child in [
            "h('text',{'data-testid':'child',style:S},'Title')",
            "h('input',{'data-testid':'child','aria-label':'Title',value:'Title',style:S})",
        ] {
            for read in ["", "onLayout:()=>{},"] {
                let source = crate::session::tests::source(&format!(
                    "const S={{{side}:'100%',padding:0,borderWidth:0}};function render(){{return h('view',{{style:{{flexDirection:'{axis}',{side}:0,{other}:200}}}},h('view',{{{read}style:{{flexDirection:'{axis}',padding:16,minWidth:0,minHeight:0}}}},{child}))}}"
                ));
                let mut page = crate::ViewSession::new(&source).unwrap();
                let display = page.layout(300, 300, 1.0).unwrap();
                let node = display
                    .nodes
                    .iter()
                    .find(|node| node.test_id == "child")
                    .unwrap();
                assert_eq!(node.bounds[index], 0.0, "{axis} {read} {child}");
            }
        }
    }
}
