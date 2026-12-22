use lingxia_view::protocol::field::{HEIGHT, IMAGE_FIT, IMAGE_SRC, WIDTH};
use lingxia_view::protocol::tag::{IMAGE, TEXT, VIEW};
use lingxia_view::{Renderer, protocol::decode_strict, scene::image::Bitmap};
use serde_json::json;
use std::collections::HashMap;

#[test]
fn image_wire_requires_source_and_rejects_invalid_fields_and_children() {
    let valid = json!([
        IMAGE,
        -1,
        "",
        "photo",
        "",
        2,
        IMAGE_SRC,
        "public/a.png",
        IMAGE_FIT,
        "contain"
    ]);
    assert_eq!(
        decode_strict(valid.as_array().unwrap()).unwrap()[0].tag,
        IMAGE
    );
    for invalid in [
        json!([IMAGE, -1, "", "", "", 0]),
        json!([IMAGE, -1, "", "", "", 1, IMAGE_SRC, 42]),
        json!([IMAGE, -1, "", "", "", 1, IMAGE_SRC, ""]),
        json!([
            IMAGE, -1, "", "", "", 2, IMAGE_SRC, "a", IMAGE_FIT, "stretch"
        ]),
        json!([VIEW, -1, "", "", "", 1, IMAGE_SRC, "a"]),
        json!([
            IMAGE, -1, "", "", "", 1, IMAGE_SRC, "a", TEXT, 0, "", "", "child", 0
        ]),
    ] {
        assert!(
            decode_strict(invalid.as_array().unwrap()).is_err(),
            "{invalid}"
        );
    }
}

#[test]
fn visible_image_budget_includes_pending_sources() {
    use image::ImageEncoder;
    let mut png = Vec::new();
    image::codecs::png::PngEncoder::new(&mut png)
        .write_image(&[255, 0, 0, 255], 1, 1, image::ExtendedColorType::Rgba8)
        .unwrap();
    let image = Bitmap::decode(&png).unwrap();
    for count in [128, 129] {
        let mut buffer = json!([VIEW, -1, "", "", "", 0]).as_array().unwrap().clone();
        let mut images = HashMap::new();
        for index in 0..count {
            let source = format!("image-{index}");
            buffer.extend(
                json!([
                    IMAGE, 0, source, "", "", 3, WIDTH, 1, HEIGHT, 1, IMAGE_SRC, source
                ])
                .as_array()
                .unwrap()
                .iter()
                .cloned(),
            );
            images.insert(source, image.clone());
        }
        let mut display = Renderer::default()
            .layout(&decode_strict(&buffer).unwrap(), 256, 256, 1.0)
            .unwrap();
        assert_eq!(display.image_sources().count(), count);
        if count == 128 {
            display.bind_images(&images).unwrap();
            assert_eq!(display.loaded_image_count(), 128);
        } else {
            assert!(display.bind_images(&HashMap::new()).is_err());
            assert!(display.bind_images(&images).is_err());
        }
    }
}
