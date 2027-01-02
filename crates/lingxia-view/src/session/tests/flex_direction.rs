use crate::{ViewSession, protocol};
use serde_json::json;

#[test]
fn flex_container_directions_reflow_without_changing_identity() {
    let source = crate::session::tests::source(
        "globalThis.direction='row';function render(){return h('view',{style:{flexDirection:direction,display:'flex',gap:10}},[0,1].map(i=>h('view',{key:String(i),'data-testid':'item'+i,style:{width:40,height:20}})))}",
    );
    let mut page = ViewSession::new(&source).unwrap();
    let mut identities = None;
    for (direction, first, second) in [
        ("row", [0.0, 0.0], [50.0, 0.0]),
        ("column", [0.0, 0.0], [0.0, 30.0]),
        ("row-reverse", [120.0, 0.0], [70.0, 0.0]),
        ("column-reverse", [0.0, 140.0], [0.0, 110.0]),
    ] {
        page.eval(&format!("direction='{direction}'")).unwrap();
        let display = page.layout(160, 160, 1.0).unwrap();
        for (id, position) in [("item0", first), ("item1", second)] {
            let node = display
                .nodes
                .iter()
                .find(|node| node.test_id == id)
                .unwrap();
            assert_eq!(
                node.bounds,
                [position[0], position[1], 40.0, 20.0],
                "{direction}"
            );
        }
        let current: Vec<_> = display
            .nodes
            .iter()
            .map(|node| node.identity.clone())
            .collect();
        if let Some(previous) = &identities {
            assert_eq!(previous, &current);
        }
        identities = Some(current);
        assert!(display.rasterize().is_ok());
    }
}

#[cfg(feature = "hot-swap")]
#[test]
fn list_detail_and_split_fit_their_panes_in_both_directions() {
    let module = super::hot_swap::written_page_module(
        r#"
import { useLocal } from '@lingxia/view';
import { ListDetail, Split } from '@liulidesign/core';

export function render() {
  const selected = useLocal<string | null>('first');
  return (
    <page>
      <ListDetail bind={selected} listLabel="Rows" data-testid="rows">
        <ListDetail.List><text>First</text></ListDetail.List>
        <ListDetail.Detail><text>Record</text></ListDetail.Detail>
      </ListDetail>
      <Split asideLabel="Notes" aside={<text>Notes</text>} data-testid="pair">
        <text>Document</text>
      </Split>
    </page>
  );
}
"#,
    );
    for language in ["en", "ar"] {
        let mut page = ViewSession::new(&module).unwrap();
        // The host keeps regular down to 576 when a window narrows.
        page.set_environment(json!({
            "appearance": "light", "insets": {"top": 0, "right": 0, "bottom": 0, "left": 0},
            "keyboard": {"height": 0}, "os": "unknown", "language": language,
            "canDock": false, "sizeClass": "regular",
        }))
        .unwrap();
        for (width, list, detail, primary, aside) in [
            (1024, 360.0, 664.0, 704.0, 320.0),
            (720, 360.0, 360.0, 400.0, 320.0),
            (600, 240.0, 360.0, 360.0, 240.0),
            (576, 240.0, 336.0, 336.0, 240.0),
        ] {
            let frame = page.layout(width, 800, 1.0).unwrap();
            let bounds = |id: &str| {
                let node = frame.nodes.iter().find(|node| node.test_id == id).unwrap();
                (node.bounds[0], node.bounds[2])
            };
            for (start, end, leading, trailing) in [
                ("rows-list", "rows-detail", list, detail),
                ("pair-primary", "pair-aside", primary, aside),
            ] {
                let expected = if language == "ar" {
                    [(trailing, leading), (0.0, trailing)]
                } else {
                    [(0.0, leading), (leading, trailing)]
                };
                assert_eq!(
                    [bounds(start), bounds(end)],
                    expected,
                    "{start} and {end} at {width} in {language}"
                );
            }
        }
    }
}

#[test]
fn wire_keeps_flex_layout_options_bounded_and_container_specific() {
    assert_eq!(
        protocol::FIELDS[protocol::field::FLEX_DIRECTION],
        ("flexDirection", "flex-direction")
    );
    assert_eq!(
        protocol::FIELDS[protocol::field::DISPLAY],
        ("display", "display")
    );
    for tag in [
        protocol::tag::TEXT,
        protocol::tag::SCROLL,
        protocol::tag::LIST,
        protocol::tag::SPAN,
    ] {
        let wire = json!([
            tag,
            -1,
            "",
            "",
            "",
            1,
            protocol::field::FLEX_DIRECTION,
            "row"
        ]);
        assert!(protocol::decode_strict(wire.as_array().unwrap()).is_err());
    }
    // A composed button, a link button among them, may lay its content out in a row.
    let wire = json!([3, -1, "", "", "", 1, protocol::field::FLEX_DIRECTION, "row"]);
    assert!(protocol::decode_strict(wire.as_array().unwrap()).is_ok());
    // Any box may leave layout.
    for tag in [2, 3, 5] {
        let wire = json!([tag, -1, "", "", "", 1, protocol::field::DISPLAY, "none"]);
        assert!(protocol::decode_strict(wire.as_array().unwrap()).is_ok());
    }
    // `contents` is a view's alone, and takes no box style or input of its own.
    let contents = |tag: usize, extra: &[serde_json::Value]| {
        let mut wire = vec![
            json!(tag),
            json!(-1),
            json!(""),
            json!(""),
            json!(""),
            json!(1 + extra.len() / 2),
        ];
        wire.extend([json!(protocol::field::DISPLAY), json!("contents")]);
        wire.extend_from_slice(extra);
        protocol::decode_strict(&wire)
    };
    assert!(contents(0, &[]).is_ok());
    assert!(contents(0, &[json!(protocol::field::COLOR), json!("#ff0000")]).is_ok());
    assert!(
        contents(2, &[])
            .unwrap_err()
            .contains("applies only to <view>")
    );
    assert!(
        contents(0, &[json!(protocol::field::PADDING), json!(4)])
            .unwrap_err()
            .contains("draws no box")
    );
    assert!(
        contents(0, &[json!(protocol::field::ON_POINTER), json!(3)])
            .unwrap_err()
            .contains("draws no box to press")
    );
    for (field, value) in [
        (protocol::field::FLEX_DIRECTION, "sideways"),
        (protocol::field::DISPLAY, "table"),
    ] {
        assert!(
            protocol::decode_strict(
                json!([0, -1, "", "", "", 1, field, value])
                    .as_array()
                    .unwrap()
            )
            .is_err()
        );
    }
}
