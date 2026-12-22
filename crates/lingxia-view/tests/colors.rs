use lingxia_view::protocol::field::{
    BACKGROUND, COLOR, DISPLAY, FONT_SIZE, GRID_COLUMN, GRID_ROW, HEIGHT, INSET_LEFT, INSET_TOP,
    WIDTH,
};
use lingxia_view::protocol::tag::{INPUT, TEXT, VIEW};
use lingxia_view::{
    Renderer,
    protocol::{color, decode_strict},
};
use serde_json::{Value, json};

fn node(wire: &mut Vec<Value>, tag: usize, parent: i64, text: &str, fields: Value) {
    let fields = fields.as_array().unwrap();
    wire.extend(
        json!([tag, parent, "", "", text, fields.len() / 2])
            .as_array()
            .unwrap()
            .clone(),
    );
    wire.extend(fields.iter().cloned());
}

#[test]
fn colors_take_css_colours_or_roles_and_refuse_malformed_text() {
    assert_eq!(color("#1234AB").unwrap(), [0x12, 0x34, 0xab, 255]);
    assert_eq!(color("#1234ab80").unwrap(), [0x12, 0x34, 0xab, 128]);
    assert_eq!(color("#ffffff00").unwrap(), [255, 255, 255, 0]);
    assert_eq!(color("#abc").unwrap(), [0xaa, 0xbb, 0xcc, 255]);
    assert_eq!(color("#abcd").unwrap(), [0xaa, 0xbb, 0xcc, 0xdd]);
    assert_eq!(color("transparent").unwrap(), [0, 0, 0, 0]);
    assert_eq!(color("rgb(255 0 0 / 50%)").unwrap(), [255, 0, 0, 128]);
    // A role is not a fixed colour; the wire takes it with an optional alpha.
    assert!(color("surface").is_err());
    for role in ["surface", "text/8", "line-strong/100"] {
        let wire = json!([TEXT, -1, "", "", "label", 1, BACKGROUND, role]);
        assert!(decode_strict(wire.as_array().unwrap()).is_ok(), "{role}");
    }
    for invalid in [
        "#12345",
        "#1234567",
        "#123456789",
        "#+00000",
        "#+0000000",
        "#000000gg",
        "#１２３",
        "123456",
        "unknown",
        "primary",
        "text/101",
        "rgb(from red r g b)",
    ] {
        assert!(color(invalid).is_err(), "{invalid}");
        for field in [COLOR, BACKGROUND] {
            let wire = json!([TEXT, -1, "", "", "label", 1, field, invalid]);
            assert!(
                decode_strict(wire.as_array().unwrap()).is_err(),
                "{invalid}"
            );
        }
    }
}

#[test]
fn translucent_stack_layers_composite_in_order_without_premultiplying_twice() {
    let mut wire = vec![];
    node(
        &mut wire,
        VIEW,
        -1,
        "",
        json!([
            WIDTH, 64, HEIGHT, 64, BACKGROUND, "#204060", DISPLAY, "grid"
        ]),
    );
    node(
        &mut wire,
        VIEW,
        0,
        "",
        json!([
            WIDTH,
            32,
            HEIGHT,
            64,
            BACKGROUND,
            "#00000080",
            GRID_COLUMN,
            "1",
            GRID_ROW,
            "1"
        ]),
    );
    node(
        &mut wire,
        VIEW,
        0,
        "",
        json!([
            WIDTH,
            32,
            HEIGHT,
            64,
            BACKGROUND,
            "#ff000000",
            INSET_LEFT,
            32,
            GRID_COLUMN,
            "1",
            GRID_ROW,
            "1"
        ]),
    );
    node(
        &mut wire,
        VIEW,
        0,
        "",
        json!([
            WIDTH,
            32,
            HEIGHT,
            32,
            BACKGROUND,
            "#ffffff80",
            INSET_TOP,
            32,
            GRID_COLUMN,
            "1",
            GRID_ROW,
            "1"
        ]),
    );
    let frame = Renderer::default()
        .layout(&decode_strict(&wire).unwrap(), 64, 64, 1.0)
        .unwrap()
        .rasterize()
        .unwrap();
    let pixels = frame.pixels.data_as_u8_slice();
    for (x, y, expected) in [
        (16, 16, [16u8, 32, 48, 255]),
        (48, 16, [32, 64, 96, 255]),
        (16, 48, [136, 144, 152, 255]),
    ] {
        let offset = (y * 64 + x) * 4;
        for channel in 0..4 {
            assert!(
                pixels[offset + channel].abs_diff(expected[channel]) <= 1,
                "pixel ({x},{y}) is {:?}",
                &pixels[offset..offset + 4]
            );
        }
    }
}

#[test]
fn transparent_text_and_inputs_keep_geometry_without_visible_ink() {
    let render = |tint: &str| {
        let mut wire = vec![];
        node(&mut wire, VIEW, -1, "", json!([BACKGROUND, "#ffffff"]));
        node(
            &mut wire,
            TEXT,
            0,
            "Alpha text",
            json!([FONT_SIZE, 24, COLOR, tint]),
        );
        node(
            &mut wire,
            INPUT,
            0,
            "",
            json!([WIDTH, 160, HEIGHT, 48, COLOR, tint, BACKGROUND, "#ffffff"]),
        );
        Renderer::default()
            .layout(&decode_strict(&wire).unwrap(), 220, 100, 1.0)
            .unwrap()
    };
    let opaque = render("#000000");
    let transparent = render("#00000000");
    assert_eq!(opaque.nodes[1].bounds, transparent.nodes[1].bounds);
    assert_eq!(opaque.nodes[2].bounds, transparent.nodes[2].bounds);
    assert!(
        opaque
            .rasterize()
            .unwrap()
            .pixels
            .data_as_u8_slice()
            .as_chunks::<4>()
            .0
            .iter()
            .any(|pixel| pixel[0] < 200)
    );
    let transparent = transparent.rasterize().unwrap();
    let ink = transparent
        .pixels
        .data_as_u8_slice()
        .as_chunks::<4>()
        .0
        .iter()
        .enumerate()
        .find(|(_, pixel)| pixel.iter().any(|channel| *channel < 254));
    assert!(
        ink.is_none(),
        "unexpected ink: {ink:?}; bounds: {:?}",
        transparent
            .nodes
            .iter()
            .map(|node| node.bounds)
            .collect::<Vec<_>>()
    );
}
