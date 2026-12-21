use lingxia_view::protocol::field::{
    FLEX_DIRECTION, FONT_SIZE, HEIGHT, LINE_HEIGHT, PADDING, TEXT_LINES, WHITE_SPACE,
};
use lingxia_view::protocol::tag::{BUTTON, INPUT, TEXT, VIEW};
use lingxia_view::{Renderer, protocol::decode_strict};
use serde_json::{Value, json};

fn wire(text: &str, lines: Option<u32>) -> Vec<Value> {
    let mut fields = vec![
        json!(FONT_SIZE),
        json!(16),
        json!(LINE_HEIGHT),
        json!(24),
        json!(PADDING),
        json!(4),
        // These texts break at authored newlines.
        json!(WHITE_SPACE),
        json!("pre-line"),
    ];
    if let Some(lines) = lines {
        fields.extend([json!(TEXT_LINES), json!(lines)]);
    }
    let mut wire = json!([
        VIEW,
        -1,
        "",
        "root",
        "",
        0,
        TEXT,
        0,
        "summary",
        "summary",
        text,
        fields.len() / 2
    ])
    .as_array()
    .unwrap()
    .clone();
    wire.extend(fields);
    wire.extend(
        json!([VIEW, 0, "after", "after", "", 1, HEIGHT, 10])
            .as_array()
            .unwrap()
            .clone(),
    );
    wire
}

#[test]
fn line_cap_limits_geometry_and_glyphs_but_keeps_the_complete_semantic_text() {
    let text = "First\nSecond\nThird";
    let mut renderer = Renderer::default();
    // The last line kept ends in an ellipsis, as CSS's line clamp ends it.
    for (limit, prefix, height) in [
        (1, "First\u{2026}", 32.0),
        (2, "First\nSecond\u{2026}", 56.0),
    ] {
        let frame = renderer
            .layout(
                &decode_strict(&wire(text, Some(limit))).unwrap(),
                300,
                180,
                1.0,
            )
            .unwrap();
        assert_eq!(frame.nodes[1].bounds[3], height);
        assert_eq!(frame.nodes[2].bounds[1], height);
        assert_eq!(frame.nodes[1].text, text);
        let expected = renderer
            .layout(&decode_strict(&wire(prefix, None)).unwrap(), 300, 180, 1.0)
            .unwrap();
        assert_eq!(
            frame.rasterize().unwrap().pixels.data_as_u8_slice(),
            expected.rasterize().unwrap().pixels.data_as_u8_slice()
        );
    }
    let full = renderer
        .layout(&decode_strict(&wire(text, None)).unwrap(), 300, 180, 1.0)
        .unwrap();
    assert_eq!(full.nodes[1].bounds[3], 80.0);
}

#[test]
fn line_cap_reflows_wrapped_unicode_at_each_width_scale_and_reuses_shaping_safely() {
    let text = "English words \u{4e2d}\u{6587} \u{1f600} \u{5e9}\u{5dc}\u{5d5}\u{5dd} ".repeat(10);
    let mut renderer = Renderer::default();
    for scale in [1.0, 2.0] {
        for width in [100, 220] {
            let clipped = renderer
                .layout(
                    &decode_strict(&wire(&text, Some(2))).unwrap(),
                    width,
                    800,
                    scale,
                )
                .unwrap();
            let all = renderer
                .layout(
                    &decode_strict(&wire(&text, None)).unwrap(),
                    width,
                    800,
                    scale,
                )
                .unwrap();
            assert_eq!(clipped.nodes[1].bounds[3], 56.0);
            assert!(all.nodes[1].bounds[3] > 56.0);
            assert_eq!(clipped.nodes[1].identity, all.nodes[1].identity);
            assert_eq!(clipped.nodes[1].text, text);
        }
    }
}

#[test]
fn line_limit_requires_a_bounded_integer_and_only_belongs_to_text() {
    for value in [
        json!(0),
        json!(-1),
        json!(1.5),
        json!(1025),
        json!("2"),
        json!(true),
        json!(null),
    ] {
        assert!(
            decode_strict(
                json!([TEXT, -1, "", "", "Text", 1, TEXT_LINES, value])
                    .as_array()
                    .unwrap()
            )
            .is_err()
        );
    }
    for tag in [VIEW, BUTTON, INPUT] {
        assert!(
            decode_strict(
                json!([tag, -1, "", "", "", 1, TEXT_LINES, 2])
                    .as_array()
                    .unwrap()
            )
            .is_err()
        );
    }
    for lines in [1, 1024] {
        assert!(
            decode_strict(
                json!([TEXT, -1, "", "", "Text", 1, TEXT_LINES, lines])
                    .as_array()
                    .unwrap()
            )
            .is_ok()
        );
    }
}

/// The root laid out as a row: its one field says so.
fn row(mut wire: Vec<Value>) -> Vec<Value> {
    wire[5] = json!(1);
    wire.splice(6..6, [json!(FLEX_DIRECTION), json!("row")]);
    wire
}

#[test]
fn hidden_lines_do_not_inflate_intrinsic_width() {
    let mut renderer = Renderer::default();
    let limited = row(wire("x\nAn exceptionally long hidden second line", Some(1)));
    let prefix = row(wire("x", None));
    let frame = renderer
        .layout(&decode_strict(&limited).unwrap(), 800, 200, 1.0)
        .unwrap();
    let reference = renderer
        .layout(&decode_strict(&prefix).unwrap(), 800, 200, 1.0)
        .unwrap();
    assert_eq!(frame.nodes[1].bounds, reference.nodes[1].bounds);
    assert!(frame.nodes[1].bounds[2] < 50.0);
}
