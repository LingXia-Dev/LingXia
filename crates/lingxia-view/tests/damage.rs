use lingxia_view::protocol::decode_strict;
use lingxia_view::protocol::field::{
    BACKDROP_BLUR, BACKGROUND, BOX_SHADOW, FILTER_BLUR, HEIGHT, INSET_LEFT, INSET_TOP, OPACITY,
    POSITION, RADIUS, WIDTH,
};
use lingxia_view::protocol::tag::VIEW;
use lingxia_view::renderer::cpu::Scratch;
use lingxia_view::{DisplayList, Renderer};
use serde_json::{Value, json};

/// Appends a view under the record at wire offset `parent`; its own offset.
fn node(wire: &mut Vec<Value>, parent: i64, fields: Value) -> i64 {
    let offset = wire.len() as i64;
    let fields = fields.as_array().unwrap();
    wire.extend(
        json!([VIEW, parent, "", "", "", fields.len() / 2])
            .as_array()
            .unwrap()
            .clone(),
    );
    wire.extend(fields.iter().cloned());
    offset
}

/// A page under a glass card, with a box beside it, one inside it, a faded box and a blurred
/// one; each argument changes one of them.
fn page(beside: &str, inside: &str, opacity: f64, blur: f64, left: i64) -> DisplayList {
    let at = |left: i64, top: i64, w: i64, h: i64| {
        vec![
            json!(POSITION),
            json!("absolute"),
            json!(INSET_LEFT),
            json!(left),
            json!(INSET_TOP),
            json!(top),
            json!(WIDTH),
            json!(w),
            json!(HEIGHT),
            json!(h),
        ]
    };
    let with = |mut base: Vec<Value>, more: Value| {
        base.extend(more.as_array().unwrap().iter().cloned());
        Value::Array(base)
    };
    let mut wire = vec![];
    node(&mut wire, -1, json!([BACKGROUND, "#204080"]));
    // Stripes for the glass to blur.
    for i in 0..6 {
        node(
            &mut wire,
            0,
            with(
                at(0, i * 40, 240, 20),
                json!([BACKGROUND, if i % 2 == 0 { "#ffcc00" } else { "#00cc88" }]),
            ),
        );
    }
    let card = node(
        &mut wire,
        0,
        with(
            at(20, 40, 140, 120),
            json!([
                BACKGROUND,
                "#ffffff60",
                RADIUS,
                16,
                BACKDROP_BLUR,
                12,
                BOX_SHADOW,
                [{"offsetY": 4, "blur": 12, "color": "#00000060"}]
            ]),
        ),
    );
    node(
        &mut wire,
        card,
        with(at(20, 20, 40, 30), json!([BACKGROUND, inside])),
    );
    node(
        &mut wire,
        0,
        with(
            at(left, 200, 30, 30),
            json!([BACKGROUND, beside, RADIUS, 6]),
        ),
    );
    node(
        &mut wire,
        0,
        with(
            at(180, 20, 40, 40),
            json!([BACKGROUND, "#ff0000", OPACITY, opacity]),
        ),
    );
    node(
        &mut wire,
        0,
        with(
            at(20, 205, 40, 40),
            json!([BACKGROUND, "#0000ff", FILTER_BLUR, blur]),
        ),
    );
    Renderer::default()
        .layout(&decode_strict(&wire).unwrap(), 360, 390, 1.5)
        .unwrap()
}

#[test]
fn a_frame_drawn_over_the_last_matches_one_drawn_whole() {
    let frames = [
        page("#ff00ff", "#00ff00", 0.5, 4.0, 190),
        // Nothing changes.
        page("#ff00ff", "#00ff00", 0.5, 4.0, 190),
        // A box away from the glass.
        page("#ffffff", "#00ff00", 0.5, 4.0, 190),
        // Moved under the glass's shadow.
        page("#ffffff", "#00ff00", 0.5, 4.0, 120),
        // Inside the glass.
        page("#ffffff", "#ff0000", 0.5, 4.0, 120),
        // A group's opacity and a blur's radius.
        page("#ffffff", "#ff0000", 0.8, 4.0, 120),
        page("#ffffff", "#ff0000", 0.8, 9.0, 120),
        // Two far apart at once: each redrawn on its own.
        page("#00ffff", "#ff0000", 0.3, 9.0, 120),
        // Everything at once: drawn whole.
        page("#ff00ff", "#00ff00", 0.5, 4.0, 190),
    ];
    let last = frames.len() - 1;
    let mut scratch = Scratch::default();
    for (index, list) in frames.into_iter().enumerate() {
        let whole = list.clone().rasterize().unwrap();
        let frame = list.rasterize_with(&mut scratch).unwrap();
        if (1..last).contains(&index) {
            assert!(frame.damage.is_some(), "frame {index} was drawn whole");
        }
        let (got, want) = (
            frame.pixels.data_as_u8_slice(),
            whole.pixels.data_as_u8_slice(),
        );
        let differing = got.iter().zip(want).filter(|(a, b)| a != b).count();
        assert_eq!(differing, 0, "frame {index} (damage {:?})", frame.damage);
        scratch.recycle(frame.pixels);
    }
}

#[test]
fn a_change_away_from_the_glass_redraws_only_its_box() {
    let mut scratch = Scratch::default();
    let first = page("#ff00ff", "#00ff00", 0.5, 4.0, 190)
        .rasterize_with(&mut scratch)
        .unwrap();
    scratch.recycle(first.pixels);
    let same = page("#ff00ff", "#00ff00", 0.5, 4.0, 190)
        .rasterize_with(&mut scratch)
        .unwrap();
    assert_eq!(same.damage, Some([0, 0, 0, 0]));
    scratch.recycle(same.pixels);
    let [x0, y0, x1, y1] = page("#ffffff", "#00ff00", 0.5, 4.0, 190)
        .rasterize_with(&mut scratch)
        .unwrap()
        .damage
        .unwrap();
    // The 30 × 30 box at 1.5 pixels a point, with a little for antialiasing.
    assert!(x0 <= 285 && x1 >= 330 && y0 <= 300 && y1 >= 345);
    assert!((x1 - x0) <= 52 && (y1 - y0) <= 52, "{x0},{y0} {x1},{y1}");
}

#[test]
fn a_hidden_page_shown_again_unchanged_draws_nothing() {
    use lingxia_view::renderer::cpu::PageScratch;
    let kept = PageScratch::default();
    let (epoch, mut scratch) = kept.take();
    let frame = page("#ff00ff", "#00ff00", 0.5, 4.0, 190)
        .rasterize_with(&mut scratch)
        .unwrap();
    scratch.recycle(frame.pixels);
    kept.put(epoch, scratch);
    // Hidden: the pixels go, the list they showed stays.
    kept.release();
    let (_, scratch) = kept.take();
    assert!(scratch.unchanged(&page("#ff00ff", "#00ff00", 0.5, 4.0, 190)));
    assert!(!scratch.unchanged(&page("#ffffff", "#00ff00", 0.5, 4.0, 190)));
}
