//! Fallback families: fontique enumerates the DirectWrite collection, but picks no CJK face of
//! its own, so these name the ones Windows UI text uses per script.
use lingxia_view::text::fonts::SystemFonts;

const FALLBACKS: [(&str, &str); 7] = [
    ("und-Hani", "Microsoft YaHei UI"),
    ("zh-Hans", "Microsoft YaHei UI"),
    ("zh-Hant", "Microsoft JhengHei UI"),
    ("ja", "Yu Gothic UI"),
    ("ko", "Malgun Gothic"),
    ("und-Thai", "Leelawadee UI"),
    // Han families end every script's chain, so symbols they hold keep their look beside Latin
    // text and beside Han text.
    ("und-Hani", "Segoe UI Symbol"),
];

pub(crate) fn system_fonts() -> SystemFonts {
    SystemFonts::from_families(
        FALLBACKS
            .iter()
            .map(|(lang, family)| ((*lang).to_owned(), (*family).to_owned()))
            .collect(),
        Some("Consolas".to_owned()),
    )
    .with_ui_sans(&["Segoe UI Variable Text", "Segoe UI Variable", "Segoe UI"])
}

#[cfg(test)]
mod tests {
    use lingxia_view::protocol::{decode_strict, field, tag};
    use lingxia_view::{Renderer, text::fonts::set_system_fonts};

    fn drawn(text: &str) -> Vec<u8> {
        set_system_fonts(super::system_fonts);
        let node = serde_json::json!([
            tag::TEXT,
            -1,
            "",
            "",
            text,
            2,
            field::FONT_SIZE,
            24,
            field::COLOR,
            "#ffffff"
        ]);
        let frame = Renderer::default()
            .layout(
                &decode_strict(node.as_array().unwrap()).unwrap(),
                96,
                40,
                1.0,
            )
            .unwrap()
            .rasterize()
            .unwrap();
        frame.pixels.data_as_u8_slice().to_vec()
    }

    #[test]
    fn a_symbol_the_text_face_lacks_is_drawn_and_not_a_box() {
        for around in ["", "a", "\u{5b8c}"] {
            // No face has this unassigned character: it draws the box.
            let missing = drawn(&format!("{around}\u{378}"));
            let without = drawn(around);
            for symbol in ["\u{2713}", "\u{2717}", "\u{2318}"] {
                let text = format!("{around}{symbol}");
                let drawn = drawn(&text);
                assert_ne!(drawn, missing, "{text}");
                assert_ne!(drawn, without, "{text}");
            }
            assert_eq!(drawn(&format!("{around}\u{379}")), missing);
        }
    }

    /// Where the ink of `text` ends: behind a bar, the widths of what stands before it tell.
    fn end(text: &str) -> usize {
        let pixels = drawn(text);
        let ink = |x: usize, y: usize| pixels[(y * 96 + x) * 4] != pixels[0];
        (0..96).rev().find(|&x| (0..40).any(|y| ink(x, y))).unwrap()
    }

    #[test]
    fn a_symbol_the_han_face_holds_keeps_its_look() {
        // There a circled digit is as wide as a character; in the symbol face it is narrower.
        for before in ["", "a", "\u{5b8c}"] {
            assert_eq!(
                end(&format!("{before}\u{2460}|")),
                end(&format!("{before}\u{5b8c}|")),
                "after {before:?}"
            );
        }
    }
}
