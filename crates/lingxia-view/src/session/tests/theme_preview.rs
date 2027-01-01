use crate::ViewSession;
use crate::protocol::scales::Scales;
use serde_json::json;

#[test]
fn theme_preview_fits_both_widths_in_both_languages() {
    let sample = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tools/lingxia-cli/src/theme/sample.js"
    ))
    .unwrap();
    let (largest, check) = lingxia_theme::reader::preference(
        &Default::default(),
        "large",
        &json!({"text-size": {"3xl": 1000}}),
    );
    assert!(check.problems.is_empty());
    let scales = Scales::from_pack(&largest, &Default::default(), 1)
        .unwrap()
        .push();
    for (width, height) in [(375, 812), (1280, 742)] {
        for (language, title, settings) in [
            ("en-US", "Spring catalog", "Print run"),
            ("zh-CN", "春季图册", "印刷设置"),
        ] {
            let mut page = ViewSession::new_with_logic(&sample, false).unwrap();
            let mut env = json!({
                "appearance": "light", "language": language, "os": "unknown",
                "insets": {"top": 0, "right": 0, "bottom": 0, "left": 0},
                "keyboard": {"height": 0}, "canDock": false,
                "sizeClass": if width == 375 { "compact" } else { "regular" }
            });
            page.set_environment(env.clone()).unwrap();
            let frame = page.layout(width, height, 1.0).unwrap();
            let nodes = &frame.nodes;
            assert!(nodes.iter().any(|node| node.text == title));
            let nav = if width == 375 { "tabs" } else { "sidebar" };
            assert!(nodes.iter().any(|node| node.test_id == nav));
            assert!(!frame.top_layer_open());
            let [left, top, bw, bh] = nodes
                .iter()
                .find(|node| {
                    node.tag == "button" && node.accessibility_label.as_deref() == Some(settings)
                })
                .unwrap()
                .bounds;
            assert!(bw > 0.0 && bh > 0.0);
            for node in nodes.iter() {
                let [x, y, w, h] = node.bounds;
                if node.tag == "text" && !node.text.is_empty() && node.opacity > 0.0 {
                    assert!(
                        x + w <= left || x >= left + bw || y + h <= top || y >= top + bh,
                        "settings covers {} at {width}",
                        node.text
                    );
                }
                assert!(
                    x >= -0.5 && x + w <= f32::from(width) + 0.5 && !node.truncated,
                    "{language} at {width}: {} {:?} {:?}",
                    node.tag,
                    node.text,
                    node.bounds
                );
                if let Some(scroll) = &node.scroll {
                    if width == 375 && node.test_id == "workspace" {
                        assert!(scroll.max_offset > 0.0);
                    } else {
                        assert!(
                            scroll.max_offset <= 0.5,
                            "{language} at {width}: {scroll:?}"
                        );
                    }
                }
            }
            for message in page.take_budget_warnings() {
                assert!(
                    !message.contains("VIEW_TEXT_OVERFLOW"),
                    "{language} at {width}: {message}"
                );
            }

            // A single line at the theme file's limit is taller than the window.
            env["scales"] = scales.clone();
            page.set_environment(env).unwrap();
            let large = page.layout(width, height, 1.0).unwrap();
            let heading = large.nodes.iter().find(|node| node.text == title).unwrap();
            assert_eq!(
                heading.resolved_style.as_ref().unwrap().font_size,
                Some(1000.0)
            );
            assert!(heading.bounds[3] >= 1000.0);
            assert!(large.nodes.iter().any(|node| {
                node.test_id == "workspace"
                    && node
                        .scroll
                        .as_ref()
                        .is_some_and(|scroll| scroll.max_offset > 0.0)
            }));
        }
    }
}
