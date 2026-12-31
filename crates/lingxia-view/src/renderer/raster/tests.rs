//! What the raster draws for whole pages, checked at the pixels that show it.
use crate::pixmap::Pixmap;
use crate::scene::image::Bitmap;
use crate::{DisplayList, ViewSession};
use std::collections::HashMap;

const SCALES: [f32; 2] = [1.0, 2.0];

fn page(body: &str, scale: f32) -> DisplayList {
    let module = crate::session::tests::source(&format!("function render(){{return {body}}}"));
    // The viewport is in device pixels: 120 points at every scale.
    let side = (120.0 * scale) as u16;
    let mut display = ViewSession::new(&module)
        .unwrap()
        .layout(side, side, scale)
        .unwrap();
    let mut photo = Pixmap::new(8, 8);
    for (index, pixel) in photo
        .data_as_u8_slice_mut()
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .enumerate()
    {
        pixel.copy_from_slice(if (index % 8 + index / 8) % 2 == 0 {
            &[200, 0, 0, 255]
        } else {
            &[0, 120, 0, 160]
        });
    }
    display
        .bind_images(&HashMap::from([(
            "photo".to_owned(),
            Bitmap::from_pixels(photo),
        )]))
        .unwrap();
    display
}

/// A drawn frame, read at layout points.
struct Shot {
    pixels: Pixmap,
    scale: f32,
}

impl Shot {
    fn of(body: &str, scale: f32) -> Self {
        let pixels = page(body, scale).rasterize().unwrap().pixels;
        Self { pixels, scale }
    }

    /// The device pixel under layout point `(x, y)`.
    fn at(&self, x: f32, y: f32) -> [u8; 4] {
        let (x, y) = ((x * self.scale) as usize, (y * self.scale) as usize);
        let w = usize::from(self.pixels.width());
        self.pixels.data_as_u8_slice().as_chunks::<4>().0[y * w + x]
    }

    fn rgba(&self) -> &[[u8; 4]] {
        self.pixels.data_as_u8_slice().as_chunks::<4>().0
    }
}

fn near(actual: [u8; 4], expected: [u8; 4], tolerance: u8, what: &str) {
    assert!(
        actual
            .iter()
            .zip(expected)
            .all(|(a, e)| a.abs_diff(e) <= tolerance),
        "{what}: {actual:?}, expected {expected:?}"
    );
}

const WHITE: [u8; 4] = [255; 4];

/// A page in `appearance`, its root bare but for one red box at the top left.
fn bare_page(appearance: &str) -> DisplayList {
    let module = crate::session::tests::source(
        "function render(){return h('view',{},h('view',{style:{width:20,height:20,backgroundColor:'#ff0000'}}))}",
    );
    let mut session = ViewSession::new(&module).unwrap();
    session
        .set_environment(serde_json::json!({"appearance":appearance,"insets":{"top":0,"right":0,"bottom":0,"left":0},
            "keyboard":{"height":0},"os":"android","language":"en","canDock":false,"reducedMotion":true}))
        .unwrap();
    session.layout(120, 120, 1.0).unwrap()
}

#[test]
fn the_frame_fill_is_the_page_palettes_canvas_in_every_look() {
    for (appearance, dark) in [("light", false), ("dark", true)] {
        let display = bare_page(appearance);
        let canvas =
            crate::theme::Palette::builtin_for(dark, false).role(lingxia_theme::Role::Canvas);
        // The GPU paths fill from the same colour.
        assert_eq!(display.canvas, canvas, "{appearance}: the list's fill");
        let shot = Shot {
            pixels: display.rasterize().unwrap().pixels,
            scale: 1.0,
        };
        near(
            shot.at(10.0, 10.0),
            [255, 0, 0, 255],
            0,
            "the page's own box",
        );
        near(
            shot.at(80.0, 80.0),
            canvas,
            0,
            &format!("{appearance}: what the page leaves bare"),
        );
    }
}

/// The same page laid out light then dark paints the same boxes on another fill: a kept
/// frame is redrawn whole.
#[test]
fn a_kept_frame_whose_fill_changes_is_redrawn_whole() {
    let (light, dark) = (bare_page("light"), bare_page("dark"));
    assert_ne!(light.canvas, dark.canvas);
    assert_eq!(dark.damage_since(&light, false), None);
    // The fill alone: the paints are the same, so only the fill says to redraw.
    let mut refilled = light.clone();
    refilled.canvas = dark.canvas;
    assert_eq!(light.damage_since(&light.clone(), false), Some(Vec::new()));
    assert_eq!(refilled.damage_since(&light, false), None);
}

#[test]
fn boxes_fill_their_rectangles_and_round_their_corners() {
    for scale in SCALES {
        let shot = Shot::of(
            "h('view',{style:{width:120,height:120,backgroundColor:'#ffffff'}},\
             h('view',{style:{height:20,backgroundColor:'#3366ff'}}),\
             h('view',{style:{height:40,borderRadius:20,backgroundColor:'#ff0000'}}),\
             h('view',{style:{height:30,borderWidth:4,borderColor:'#000000',backgroundColor:'#00ff00'}}),\
             h('view',{style:{height:20,backgroundColor:'#ff000080'}}))",
            scale,
        );
        near(shot.at(60.0, 10.0), [0x33, 0x66, 0xff, 255], 0, "box");
        near(shot.at(60.0, 40.0), [255, 0, 0, 255], 0, "rounded box");
        near(shot.at(1.0, 21.0), WHITE, 0, "outside the rounded corner");
        let edge = shot.at(6.0, 25.0);
        assert!(
            edge[1] > 0 && edge[1] < 255,
            "corner edge antialiased: {edge:?}"
        );
        near(shot.at(1.5, 75.0), [0, 0, 0, 255], 0, "border");
        near(
            shot.at(60.0, 75.0),
            [0, 255, 0, 255],
            0,
            "inside the border",
        );
        near(
            shot.at(60.0, 100.0),
            [255, 127, 127, 255],
            2,
            "translucent box over white",
        );
    }
}

#[test]
fn shadows_fall_outside_their_box_and_blur_soften_them() {
    for scale in SCALES {
        let shot = Shot::of(
            "h('view',{style:{width:120,height:120,padding:20,gap:20,backgroundColor:'#ffffff'}},\
             h('view',{style:{width:30,height:30,backgroundColor:'#ffffff',boxShadow:[{offsetX:10,offsetY:10,color:'#000000'}]}}),\
             h('view',{style:{width:30,height:30,backgroundColor:'#ffffff',boxShadow:[{blur:8,color:'#000000'}]}}))",
            scale,
        );
        near(
            shot.at(35.0, 35.0),
            WHITE,
            0,
            "the box covers its own shadow",
        );
        near(
            shot.at(55.0, 55.0),
            [0, 0, 0, 255],
            0,
            "hard shadow past the box",
        );
        near(shot.at(10.0, 10.0), WHITE, 0, "nothing far from the box");
        let near_edge = shot.at(51.0, 85.0)[0];
        let farther = shot.at(55.0, 85.0)[0];
        assert!(
            near_edge < farther && farther < 255,
            "{near_edge} then {farther}"
        );
        assert!(near_edge > 0, "a blurred shadow is never solid at its edge");
    }
}

#[test]
fn gradients_run_their_stops_and_images_keep_their_texels() {
    for scale in SCALES {
        let shot = Shot::of(
            "h('view',{style:{width:120,height:120,backgroundColor:'#ffffff'}},\
             h('view',{style:{height:20,backgroundImage:{direction:'right',stops:[{offset:0,color:'#ff0000'},{offset:1,color:'#0000ff'}]}}}),\
             h('image',{src:'photo',style:{width:8,height:8}}),\
             h('image',{src:'photo',style:{width:40,height:40,borderRadius:8}}))",
            scale,
        );
        let [left, middle, right] = [1.0, 60.0, 119.0].map(|x| shot.at(x, 10.0));
        assert!(left[0] > 240 && left[2] < 15, "{left:?}");
        assert!(right[2] > 240 && right[0] < 15, "{right:?}");
        assert!(middle[0] > 60 && middle[2] > 60, "{middle:?}");
        // At 1× each texel is a device pixel; at 2× the image is filtered.
        near(shot.at(0.0, 20.0), [200, 0, 0, 255], 0, "first texel");
        if scale == 1.0 {
            near(
                shot.at(1.5, 20.5),
                [95, 215, 95, 255],
                2,
                "second texel over white",
            );
        }
        near(
            shot.at(0.5, 28.5),
            WHITE,
            0,
            "outside the large image's rounded corner",
        );
    }
}

#[test]
fn text_draws_ink_and_bold_draws_more_of_it() {
    let ink = |weight: u16, scale: f32| {
        let shot = Shot::of(
            &format!(
                "h('view',{{style:{{width:120,height:120,backgroundColor:'#ffffff'}}}},\
                 h('text',{{style:{{fontSize:20,fontWeight:{weight},color:'#000000'}}}},'Hello'))"
            ),
            scale,
        );
        shot.rgba()
            .iter()
            .map(|p| u32::from(255 - p[0]))
            .sum::<u32>()
    };
    for scale in SCALES {
        let regular = ink(400, scale);
        assert!(regular > 0, "text draws");
        assert!(ink(700, scale) > regular * 11 / 10, "bold is heavier");
    }
}

/// Turned, and in a font that only the platform outlines, a bold the face lacks is as bold.
#[test]
fn a_bold_the_face_lacks_is_bolder_however_its_outlines_are_drawn() {
    crate::text::outlines::outline_squares();
    let own = include_bytes!("../../session/tests/wide.ttf").to_vec();
    // The same font with its outlines under a tag only a platform reads.
    let mut outlined = own.clone();
    let tables = usize::from(u16::from_be_bytes([own[4], own[5]]));
    let (records, _) = outlined[12..12 + 16 * tables].as_chunks_mut::<16>();
    let glyf = records.iter_mut().find(|r| r.starts_with(b"glyf")).unwrap();
    glyf[..4].copy_from_slice(&crate::text::fonts::HIDDEN_HVGL);
    records.sort();
    for (font, platform) in [(own, false), (outlined, true)] {
        let ink = |weight: u16, turned: u16| {
            let mut page = ViewSession::new(&crate::session::tests::source(&format!(
                "configureFonts([{{family:'Wide',src:'wide.ttf'}}]);\
                 function render(){{return h('view',{{style:{{width:120,height:120,padding:30,alignItems:'flex-start',backgroundColor:'#ffffff'}}}},\
                 h('text',{{style:{{fontFamily:'Wide',fontSize:36,fontWeight:{weight},color:'#000000',rotate:{turned}}}}},'m'))}}"
            )))
            .unwrap();
            page.register_font("Wide", font.clone()).unwrap();
            let frame = page.layout(120, 120, 1.0).unwrap();
            assert!(frame.commands.iter().any(|paint| matches!(paint,
                crate::scene::paint::Paint::Text { font: drawn, .. }
                    if drawn.data.data() == &font[..]
                        && crate::text::outlines::external(drawn) == platform)));
            let pixels = frame.rasterize().unwrap().pixels;
            let drawn = pixels.data_as_u8_slice().as_chunks::<4>().0;
            drawn.iter().map(|p| f64::from(255 - p[0])).sum::<f64>()
        };
        let [regular, bold] = [400, 700].map(|weight| ink(weight, 0));
        assert!(bold > regular * 1.04, "{platform}: {regular} {bold}");
        for (weight, upright) in [(400, regular), (700, bold)] {
            let turned = ink(weight, 30);
            assert!(
                (turned / upright - 1.0).abs() < 0.015,
                "{platform} {weight}: {upright}, turned {turned}"
            );
        }
    }
}

#[test]
fn clipped_text_shows_the_gradient_only_through_its_glyphs() {
    for scale in SCALES {
        let shot = Shot::of(
            "h('view',{style:{width:120,height:120,backgroundColor:'#ffffff'}},\
             h('text',{style:{alignSelf:'flex-start',fontSize:24,fontWeight:700,color:'#00000000',backgroundClip:'text',\
             backgroundImage:{direction:'right',stops:[{offset:0,color:'#ff0000'},{offset:1,color:'#0000ff'}]}}},'WWWW'))",
            scale,
        );
        let inked: Vec<_> = shot.rgba().iter().filter(|p| p[1] < 100).collect();
        assert!(
            inked.iter().any(|p| p[0] > 200 && p[2] < 80),
            "red ink on the left"
        );
        assert!(
            inked.iter().any(|p| p[2] > 200 && p[0] < 80),
            "blue ink on the right"
        );
        let total = shot.rgba().len();
        assert!(
            inked.len() < total / 2,
            "the gradient fills only the glyphs"
        );
    }
}

#[test]
fn clips_opacity_masks_and_blurs_shape_their_content() {
    for scale in SCALES {
        let shot = Shot::of(
            "h('view',{style:{display:'grid',width:120,height:120,backgroundColor:'#ffffff'}},\
             h('scroll',{style:{gridColumn:'1',gridRow:'1',width:80,height:50,borderRadius:16}},\
             h('view',{style:{opacity:0.5}},h('view',{style:{height:100,backgroundColor:'#ff0000'}}))),\
             h('view',{style:{gridColumn:'1',gridRow:'1',left:20,top:60,width:30,height:30,backgroundColor:'#0000ff',filter:'blur(3px)'}}),\
             h('view',{style:{gridColumn:'1',gridRow:'1',left:70,top:60,width:40,height:40,backgroundColor:'#ff8800',\
             maskImage:[{to:'bottom',stops:[{offset:0,alpha:1},{offset:1,alpha:0}]}]}}))",
            scale,
        );
        near(shot.at(40.0, 25.0), [255, 127, 127, 255], 2, "half opacity");
        near(shot.at(1.0, 1.0), WHITE, 0, "clipped by the rounded scroll");
        near(shot.at(62.0, 55.0), WHITE, 0, "clipped below the scroll");
        let core = shot.at(35.0, 75.0);
        assert!(
            core[2] > 200 && core[0] < 60,
            "blurred box keeps its core: {core:?}"
        );
        let halo = shot.at(18.0, 75.0);
        assert!(
            halo[0] < 255 && halo[0] > 100,
            "blur spreads past the box: {halo:?}"
        );
        let (top, bottom) = (shot.at(90.0, 62.0), shot.at(90.0, 98.0));
        assert!(
            top[2] < bottom[2],
            "the mask fades downward: {top:?} {bottom:?}"
        );
    }
}

#[test]
fn a_backdrop_blurs_only_what_lies_beneath_it() {
    for scale in SCALES {
        let shot = Shot::of(
            "h('view',{style:{display:'grid',width:120,height:120,backgroundColor:'#ffffff'}},\
             h('view',{style:{gridColumn:'1',gridRow:'1',width:120,height:60,backgroundColor:'#ff0000'}}),\
             h('view',{style:{gridColumn:'1',gridRow:'1',width:60,height:120,backgroundColor:'#0000ff'}}),\
             h('view',{style:{gridColumn:'1',gridRow:'1',left:20,top:20,width:80,height:80,borderRadius:16,\
             backdropFilter:'blur(8px)',backgroundColor:'#ffffff40'}}))",
            scale,
        );
        near(
            shot.at(58.0, 10.0),
            [0, 0, 255, 255],
            0,
            "sharp left of the edge outside",
        );
        near(
            shot.at(62.0, 10.0),
            [255, 0, 0, 255],
            0,
            "sharp right of the edge outside",
        );
        let mixed = shot.at(60.0, 40.0);
        assert!(
            mixed[0] > 60 && mixed[2] > 60,
            "blurred across the edge: {mixed:?}"
        );
        near(
            shot.at(21.0, 21.0),
            [0, 0, 255, 255],
            0,
            "outside the glass's corner",
        );
    }
}

#[test]
fn the_composited_path_draws_what_the_direct_path_does() {
    let body = "h('view',{style:{width:120,height:120,padding:6,gap:4,backgroundColor:'#ffffff'}},\
        h('view',{style:{height:24,borderRadius:10,backgroundColor:'#ff336680',boxShadow:[{blur:6,color:'#00000060'}]}}),\
        h('view',{style:{opacity:0.6}},h('text',{style:{fontSize:14}},'Hello raster')),\
        h('view',{style:{height:24,backgroundImage:{direction:'bottom',stops:[{offset:0,color:'#00ff00'},{offset:1,color:'#ff00ff'}]}}}))";
    for scale in SCALES {
        let direct = page(body, scale).rasterize().unwrap().pixels;
        let composited = page(body, scale).rasterize_composited().unwrap().pixels;
        let (d, c) = (direct.data_as_u8_slice(), composited.data_as_u8_slice());
        let worst = d.iter().zip(c).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
        assert!(worst <= 2, "@{scale}x: off by {worst}");
    }
}

#[test]
fn bands_draw_what_one_painter_draws() {
    let body = "h('view',{style:{width:120,height:120,padding:6,gap:4,backgroundColor:'#ffffff'}},\
        h('view',{style:{height:24,borderRadius:10,backgroundColor:'#ff336680',boxShadow:[{blur:6,color:'#00000060'}]}}),\
        h('view',{style:{height:30,backgroundColor:'#0000ff',filter:'blur(4px)'}},\
            h('canvas',{paint:dots,'aria-label':'Blurred dots',style:{height:30}})),\
        h('text',{style:{fontSize:14}},'Hello raster bands'),\
        h('canvas',{paint:dots,'aria-label':'Dots',style:{height:24}}),\
        h('view',{style:{height:30,backgroundColor:'#ff8800',maskImage:[{to:'bottom',stops:[{offset:0,alpha:1},{offset:1,alpha:0}]}]}}),\
        h('view',{style:{position:'absolute',left:8,top:9,width:100,height:97,borderRadius:28,borderWidth:1,borderStyle:'dashed',borderColor:'#7788aa',rotate:7}}))";
    let body = format!(
        "(()=>{{const dots=ctx=>{{ctx.fillStyle='#22aa44';ctx.points([10,5,40,20,70,12,95,25],6);ctx.strokeStyle='#ff0000';ctx.lineWidth=3;ctx.strokeRect(2,2,60,20)}};return {body}}})()"
    );
    let body = body.as_str();
    for scale in SCALES {
        let banded = page(body, scale).rasterize().unwrap().pixels;
        let mut whole = page(body, scale);
        let mut commands = std::mem::take(&mut whole.commands);
        super::paint::fold_opacity(&mut commands);
        let full = super::canvas::IRect::frame(whole.width, whole.height);
        let width = full.width();
        let mut buffers = super::Buffers::default();
        // The band height follows the host's cores: no height may show in the pixels.
        let mut drawn = |rows: usize| {
            let mut pixels = Pixmap::new(whole.width, whole.height);
            let px = super::backend::pixels(&mut pixels);
            px.fill(whole.canvas);
            let shared =
                std::sync::Arc::new(super::painter::SharedBlurs::new(full, commands.len()));
            for (index, band) in px.chunks_mut(rows * width).enumerate() {
                let y0 = (index * rows) as i32;
                let y1 = y0 + (band.len() / width) as i32;
                let rect = super::canvas::IRect::new(0, y0, full.x1, y1);
                let mut painter = super::painter::Painter::band(band, rect, &mut buffers);
                painter.shared = Some(shared.clone());
                whole
                    .paint_raster(&mut painter, kurbo::Affine::IDENTITY, &commands)
                    .unwrap();
                painter.finish();
            }
            pixels
        };
        let one = drawn(full.height());
        assert!(
            banded.data_as_u8_slice() == one.data_as_u8_slice(),
            "@{scale}x: bands differ from one painter"
        );
        for rows in [1, 13, 32, 37, 45, 64] {
            assert!(
                drawn(rows).data_as_u8_slice() == one.data_as_u8_slice(),
                "@{scale}x: bands of {rows} rows differ from one painter"
            );
        }
    }
}

#[test]
fn a_paint_an_opaque_image_covers_is_left_out_and_no_pixel_changes() {
    // Boxes under photos at fractional places: one inside the first, one past its edge, one
    // past the contained photo's letterbox; then a page under a full-page photo on a screen
    // no whole number of points wide. Wrapped in a page-sized clip, the photos hide nothing.
    let boxes = "h('view',{style:{position:'absolute',left:12.3,top:9.6,width:70,height:50,backgroundColor:'#ff0000'}}),\
        h('view',{style:{position:'absolute',left:5,top:5,width:30,height:30,borderRadius:6,backgroundColor:'#0000ff'}}),\
        h('view',{style:{position:'absolute',left:30,top:80,width:60,height:30,backgroundColor:'#00ff00'}})";
    let photos = "h('image',{src:'photo',style:{position:'absolute',left:10.3,top:7.6,width:90.5,height:70.2,objectFit:'cover'}}),\
        h('image',{src:'photo',style:{position:'absolute',left:20.2,top:78.3,width:90,height:40,objectFit:'contain'}})";
    let full = "h('image',{src:'photo',style:{position:'absolute',left:0,top:0,width:'100%',height:'100%',objectFit:'cover'}})";
    let page = |under: &str, over: &str, wrap: bool| {
        let over = if wrap {
            format!(
                "h('view',{{style:{{position:'absolute',left:0,top:0,width:'100%',height:'100%',overflow:'hidden'}}}},{over})"
            )
        } else {
            over.to_owned()
        };
        let children = [under, &over]
            .into_iter()
            .filter(|c| !c.is_empty())
            .collect::<Vec<_>>()
            .join(",");
        format!(
            "h('view',{{style:{{width:'100%',height:'100%',backgroundColor:'#ffffff'}}}},{children})"
        )
    };
    let mut photo = Pixmap::new(16, 12);
    for (index, pixel) in photo
        .data_as_u8_slice_mut()
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .enumerate()
    {
        pixel.copy_from_slice(&[(index * 37 % 256) as u8, (index * 11 % 256) as u8, 90, 255]);
    }
    photo.set_may_have_transparency(false);
    let images = HashMap::from([("photo".to_owned(), Bitmap::from_pixels(photo))]);
    for scale in [1.0, 2.75] {
        let draw = |body: &str| {
            let module =
                crate::session::tests::source(&format!("function render(){{return {body}}}"));
            let side = (120.5 * scale) as u16;
            let mut list = ViewSession::new(&module)
                .unwrap()
                .layout(side, side, scale)
                .unwrap();
            list.bind_images(&images).unwrap();
            list
        };
        // The box inside the first photo; the page's background under the full one.
        for (under, over) in [(boxes, photos), ("", full)] {
            let list = draw(&page(under, over, false));
            let frame = super::canvas::IRect::frame(list.width, list.height);
            let hidden = list
                .hidden(kurbo::Affine::IDENTITY, &list.commands, frame)
                .unwrap();
            assert_eq!(hidden.iter().filter(|h| **h).count(), 1, "@{scale}x {over}");
            let (a, b) = (
                list.rasterize().unwrap().pixels,
                draw(&page(under, over, true)).rasterize().unwrap().pixels,
            );
            let differing = a
                .data_as_u8_slice()
                .chunks(4)
                .zip(b.data_as_u8_slice().chunks(4))
                .position(|(p, q)| p != q);
            assert!(
                differing.is_none(),
                "@{scale}x {over}: pixel {differing:?} differs"
            );
        }
    }
}

#[test]
fn a_web_view_on_the_cpu_draws_its_capture_at_its_own_size_inside_its_box() {
    use crate::scene::paint::Paint;
    let key = "raster-test/wv-1";
    crate::renderer::video_configure(key, Ok(crate::scene::video::Media::WebView(key.to_owned())));
    let picture = crate::scene::webview::picture_src(key);
    const GREEN: [u8; 4] = [0, 200, 0, 255];
    for scale in SCALES {
        let mut display = page(
            "h('view',{style:{width:'100%',height:'100%',backgroundColor:'#ffffff'}})",
            scale,
        );
        // The box is 60 × 40 points at (10, 10); the capture, taken at another size, 80 × 20.
        display.commands.push(Paint::Video {
            player: key.to_owned(),
            bounds: [10.0, 10.0, 60.0, 40.0],
            radius: 0.0,
            fit: crate::scene::image::Fit::Natural,
            position: [0.0, 0.0],
        });
        assert!(display.image_sources().any(|src| src == picture));
        let mut capture = Pixmap::new((80.0 * scale) as u16, (20.0 * scale) as u16);
        for pixel in capture.data_as_u8_slice_mut().as_chunks_mut::<4>().0 {
            pixel.copy_from_slice(&GREEN);
        }
        display
            .bind_images(&HashMap::from([(
                picture.clone(),
                Bitmap::from_pixels(capture),
            )]))
            .unwrap();
        let shot = Shot {
            pixels: display.rasterize().unwrap().pixels,
            scale,
        };
        near(shot.at(20.0, 20.0), GREEN, 0, "the capture");
        near(shot.at(65.0, 25.0), GREEN, 0, "the capture, unscaled");
        near(shot.at(75.0, 20.0), WHITE, 0, "past the box");
        near(
            shot.at(30.0, 40.0),
            WHITE,
            0,
            "in the box, past the capture",
        );
    }
}

#[test]
fn an_opacity_group_bounded_by_its_content_draws_what_a_whole_page_group_does() {
    use std::sync::atomic::Ordering;
    // A faded card with a border, text and a fainter group inside, and a shadowed box, at
    // fractional places.
    let page_body = "h('view',{style:{width:'100%',height:'100%',backgroundColor:'#ffffff'}},\
        h('view',{style:{position:'absolute',left:0,top:0,width:'100%',height:'100%',opacity:0.6}},\
        h('view',{style:{position:'absolute',left:20.4,top:30.7,width:60.3,height:40.2,borderRadius:8,borderWidth:2,borderColor:'#000000',backgroundColor:'#3366cc'}},\
            h('text',{style:{fontSize:11,color:'#ffffff'}},'faded'),\
            h('view',{style:{position:'absolute',left:30,top:12,width:14,height:14,opacity:0.5}},\
                h('view',{style:{width:14,height:7,backgroundColor:'#ffcc00'}}),\
                h('view',{style:{width:14,height:7,backgroundColor:'#00ccff'}}))),\
        h('view',{style:{position:'absolute',left:70.2,top:80.5,width:30,height:20,backgroundColor:'#ffffff',boxShadow:'0 4px 10px rgba(0,0,0,0.5)'}})))";
    for scale in SCALES {
        let display = page(page_body, scale);
        let groups = display
            .opacity_bounds(kurbo::Affine::IDENTITY, &display.commands)
            .unwrap();
        let side = (120.0 * scale) as usize;
        let rect = groups
            .iter()
            .flatten()
            .next()
            .copied()
            .expect("a group is bounded");
        assert!(rect.area() < side * side / 2, "{rect:?} at {scale}");
        let bounded = Shot::of(page_body, scale);
        super::paint::UNBOUNDED_GROUPS.store(true, Ordering::Relaxed);
        let whole = Shot::of(page_body, scale);
        super::paint::UNBOUNDED_GROUPS.store(false, Ordering::Relaxed);
        assert!(
            bounded.rgba() == whole.rgba(),
            "the frames differ at {scale}"
        );
    }
}

#[test]
fn a_page_its_own_opaque_fill_covers_draws_no_background_and_no_pixel_shows_through() {
    // Flat and composited (a backdrop), at a fractional scale; a rounded or see-through page
    // fill leaves the background drawn.
    let card = "h('view',{style:{position:'absolute',left:10.3,top:20.6,width:70,height:40,borderRadius:8,backgroundColor:'#ffffffcc',boxShadow:'0 4px 10px rgba(0,0,0,0.5)'}})";
    let glass = "h('view',{style:{position:'absolute',left:10.3,top:20.6,width:70,height:40,borderRadius:8,backgroundColor:'#ffffff80',backdropFilter:'blur(6px)'}})";
    let page = |fill: &str, radius: u8, child: &str| {
        format!(
            "h('view',{{style:{{width:'100%',height:'100%',borderRadius:{radius},backgroundColor:'{fill}'}}}},{child})"
        )
    };
    for scale in [1.0, 2.75] {
        let side = (120.0 * scale) as u16;
        let draw = |body: &str, garbage: u8| {
            let module =
                crate::session::tests::source(&format!("function render(){{return {body}}}"));
            let list = ViewSession::new(&module)
                .unwrap()
                .layout(side, side, scale)
                .unwrap();
            let frame = super::canvas::IRect::frame(list.width, list.height);
            let covered = list.covers(frame);
            let mut recycled = Pixmap::new(side, side);
            recycled.data_as_u8_slice_mut().fill(garbage);
            let mut scratch = crate::renderer::cpu::Scratch::default();
            scratch.recycle(recycled);
            (covered, list.rasterize_with(&mut scratch).unwrap().pixels)
        };
        for child in [card, glass] {
            for (fill, radius, covers) in [
                ("#3366cc", 0, true),
                ("#3366cc", 12, false),
                ("#3366cc80", 0, false),
            ] {
                let body = page(fill, radius, child);
                let (covered, a) = draw(&body, 0x5a);
                let (_, b) = draw(&body, 0xa5);
                assert_eq!(covered, covers, "@{scale}x {fill} r{radius}");
                assert!(
                    a.data_as_u8_slice() == b.data_as_u8_slice(),
                    "@{scale}x {fill} r{radius}: an earlier frame shows through"
                );
            }
        }
    }
}

#[test]
fn a_backdrop_kept_from_an_earlier_frame_draws_what_a_fresh_one_does() {
    // Frames drawn in turn over one scratch: the glass's own label changes (its backdrop is
    // reused and only the label redrawn), the kept backdrop is dropped (the frame is drawn
    // whole), then the stripe beneath it changes (filtered anew). Each equals a fresh draw.
    let page = |stripe: &str, label: &str| {
        format!(
            "h('view',{{style:{{width:'100%',height:'100%',backgroundColor:'#ffffff'}}}},\
            h('view',{{style:{{position:'absolute',left:0,top:30,width:'100%',height:20,backgroundColor:'{stripe}'}}}}),\
            h('view',{{style:{{position:'absolute',left:10.3,top:20.6,width:70,height:40,borderRadius:8,backgroundColor:'#ffffff40',backdropFilter:'blur(6px)'}}}},\
                h('text',{{style:{{fontSize:11,color:'#000000'}}}},'{label}')))"
        )
    };
    for scale in [1.0, 2.75] {
        let side = (120.0 * scale) as u16;
        let list = |body: &str| {
            let module =
                crate::session::tests::source(&format!("function render(){{return {body}}}"));
            ViewSession::new(&module)
                .unwrap()
                .layout(side, side, scale)
                .unwrap()
        };
        let mut scratch = crate::renderer::cpu::Scratch::default();
        // The glass and its blur margin, in device pixels.
        let glass = (100.0 * scale) as u16;
        for (stripe, label, drop, narrow) in [
            ("#3366cc", "a", false, false),
            ("#3366cc", "b", false, true),
            ("#3366cc", "b", false, true),
            ("#3366cc", "c", true, false),
            ("#cc3366", "c", false, false),
            ("#3366cc", "d", false, false),
        ] {
            if drop {
                scratch.backdrops = Default::default();
            }
            let body = page(stripe, label);
            let frame = list(&body).rasterize_with(&mut scratch).unwrap();
            let width = frame.damage.map(|[x0, _, x1, _]| x1 - x0);
            assert_eq!(
                width.is_some_and(|w| w < glass),
                narrow,
                "@{scale}x {stripe} {label}: damage {:?}",
                frame.damage
            );
            let kept = frame.pixels;
            let fresh = list(&body).rasterize().unwrap().pixels;
            assert!(
                kept.data_as_u8_slice() == fresh.data_as_u8_slice(),
                "@{scale}x {stripe} {label}: a kept backdrop differs from a fresh one"
            );
            scratch.recycle(kept);
        }
        assert_eq!(
            scratch.backdrops.len(),
            1,
            "only the last frame's @{scale}x"
        );
    }
}

#[test]
fn transforms_an_animating_node_adds_shift_neither_the_damage_nor_a_kept_backdrop() {
    // The second frame changes the label and sets the transform in effect between its paints,
    // as an animating node does: only the label is redrawn, over the kept backdrop.
    let page = |label: &str| {
        format!(
            "h('view',{{style:{{width:'100%',height:'100%',backgroundColor:'#ffffff'}}}},\
            h('view',{{style:{{position:'absolute',left:0,top:30,width:'100%',height:20,backgroundColor:'#3366cc'}}}}),\
            h('view',{{style:{{position:'absolute',left:10.3,top:20.6,width:70,height:40,borderRadius:8,backgroundColor:'#ffffff40',backdropFilter:'blur(6px)'}}}},\
                h('text',{{style:{{fontSize:11,color:'#000000'}}}},'{label}')))"
        )
    };
    let scale = 2.75;
    let side = (120.0 * scale) as u16;
    let list = |body: &str| {
        let module = crate::session::tests::source(&format!("function render(){{return {body}}}"));
        ViewSession::new(&module)
            .unwrap()
            .layout(side, side, scale)
            .unwrap()
    };
    use crate::scene::paint::Paint;
    let identity = Paint::Transform(kurbo::Affine::IDENTITY);
    // Throughout, or only just before the backdrop, where it splits the plan's draws.
    let throughout = |commands: &mut Vec<Paint>| {
        for at in (0..=commands.len()).rev().step_by(3) {
            commands.insert(at, identity.clone());
        }
    };
    let before_backdrop = |commands: &mut Vec<Paint>| {
        let at = commands
            .iter()
            .position(|paint| matches!(paint, Paint::Backdrop { .. }))
            .expect("a backdrop");
        commands.insert(at, identity.clone());
    };
    for (index, insert) in [&throughout as &dyn Fn(&mut Vec<Paint>), &before_backdrop]
        .into_iter()
        .enumerate()
    {
        let mut scratch = crate::renderer::cpu::Scratch::default();
        let first = list(&page("a")).rasterize_with(&mut scratch).unwrap();
        scratch.recycle(first.pixels);
        let mut second = list(&page("b"));
        insert(&mut second.commands);
        let fresh = list(&page("b")).rasterize().unwrap().pixels;
        let frame = second.rasterize_with(&mut scratch).unwrap();
        let [x0, _, x1, _] = frame.damage.expect("a partial frame");
        assert!(
            x1 - x0 < (60.0 * scale) as u16,
            "#{index} damage {:?}",
            frame.damage
        );
        assert!(
            frame.pixels.data_as_u8_slice() == fresh.data_as_u8_slice(),
            "#{index}"
        );
        assert_eq!(
            scratch.backdrops.len(),
            1,
            "#{index}: the kept backdrop is reused"
        );
    }
}

#[test]
fn a_change_beneath_but_away_from_a_backdrop_keeps_it_for_the_next_frame() {
    // A box far below the glass, painted before it, changes colour: the glass's key changes,
    // its pixels do not. The next frame, changing only a dot on the glass, redraws only that.
    let page = |far: &str, label: &str| {
        format!(
            "h('view',{{style:{{width:'100%',height:'100%',backgroundColor:'#ffffff'}}}},\
            h('view',{{style:{{position:'absolute',left:0,top:30,width:'100%',height:20,backgroundColor:'#3366cc'}}}}),\
            h('view',{{style:{{position:'absolute',left:10,top:100,width:30,height:12,backgroundColor:'{far}'}}}}),\
            h('view',{{style:{{position:'absolute',left:10.3,top:20.6,width:70,height:40,borderRadius:8,backgroundColor:'#ffffff40',backdropFilter:'blur(6px)'}}}},\
                h('view',{{style:{{width:8,height:8,backgroundColor:'{label}'}}}})))"
        )
    };
    for scale in [1.0, 2.75] {
        let side = (120.0 * scale) as u16;
        let list = |body: &str| {
            let module =
                crate::session::tests::source(&format!("function render(){{return {body}}}"));
            ViewSession::new(&module)
                .unwrap()
                .layout(side, side, scale)
                .unwrap()
        };
        let mut scratch = crate::renderer::cpu::Scratch::default();
        for (far, label, partial) in [
            ("#00aa00", "#000000", false),
            ("#aa0000", "#000000", true),
            ("#aa0000", "#ffffff", true),
            ("#0000aa", "#ffffff", true),
        ] {
            let body = page(far, label);
            let frame = list(&body).rasterize_with(&mut scratch).unwrap();
            // A partial frame here is narrow: the far box, then the dot.
            let narrow = frame
                .damage
                .is_some_and(|[x0, _, x1, _]| x1 - x0 < (60.0 * scale) as u16);
            assert_eq!(
                narrow, partial,
                "@{scale}x {far} {label}: {:?}",
                frame.damage
            );
            let fresh = list(&body).rasterize().unwrap().pixels;
            assert!(
                frame.pixels.data_as_u8_slice() == fresh.data_as_u8_slice(),
                "@{scale}x {far} {label}"
            );
            scratch.recycle(frame.pixels);
        }
        assert_eq!(scratch.backdrops.len(), 1, "@{scale}x");
    }
}

#[test]
fn a_large_kept_backdrop_placed_through_its_copy_draws_what_a_fresh_one_does() {
    // Glass well past the copy threshold, over stripes, with rounded corners: drawn cold, then
    // whole again twice with the backdrop kept (the copy filled, then read).
    let body = "h('view',{style:{width:'100%',height:'100%',backgroundColor:'#ffffff'}},\
        h('view',{style:{position:'absolute',left:0,top:40,width:'100%',height:60,backgroundColor:'#3366cc'}}),\
        h('view',{style:{position:'absolute',left:0,top:160,width:'100%',height:45,backgroundColor:'#cc3366'}}),\
        h('view',{style:{position:'absolute',left:20.3,top:30.6,width:300,height:280,borderRadius:24,backgroundColor:'#ffffff40',backdropFilter:'blur(20px)'}},\
            h('view',{style:{width:40,height:40,backgroundColor:'#000000'}})))";
    for scale in [1.0, 2.75] {
        let side = (340.0 * scale) as u16;
        let list = || {
            let module =
                crate::session::tests::source(&format!("function render(){{return {body}}}"));
            ViewSession::new(&module)
                .unwrap()
                .layout(side, side, scale)
                .unwrap()
        };
        let fresh = list().rasterize().unwrap().pixels;
        let mut scratch = crate::renderer::cpu::Scratch::default();
        for pass in 0..3 {
            let frame = list().rasterize_with(&mut scratch).unwrap();
            assert!(frame.damage.is_none(), "drawn whole");
            assert!(
                frame.pixels.data_as_u8_slice() == fresh.data_as_u8_slice(),
                "@{scale}x pass {pass}"
            );
            scratch.recycle(frame.pixels);
            scratch.forget_frame();
        }
    }
}

#[test]
fn a_hidden_page_keeps_its_filtered_backdrops_and_draws_whole_with_them_when_shown() {
    let body = "h('view',{style:{width:'100%',height:'100%',backgroundColor:'#ffffff'}},\
        h('view',{style:{position:'absolute',left:0,top:40,width:'100%',height:60,backgroundColor:'#3366cc'}}),\
        h('view',{style:{position:'absolute',left:20,top:30,width:200,height:120,borderRadius:16,backgroundColor:'#ffffff40',backdropFilter:'blur(12px)'}}))";
    let list = || {
        let module = crate::session::tests::source(&format!("function render(){{return {body}}}"));
        ViewSession::new(&module)
            .unwrap()
            .layout(240, 200, 2.0)
            .unwrap()
    };
    let page = crate::renderer::cpu::PageScratch::default();
    let (epoch, mut scratch) = page.take();
    let frame = list().rasterize_with(&mut scratch).unwrap();
    scratch.recycle(frame.pixels);
    page.put(epoch, scratch);
    page.release();
    let (_, mut scratch) = page.take();
    assert!(scratch.pixmap.is_none(), "the pixels went");
    assert_eq!(scratch.backdrops.len(), 1, "the filtered backdrop stayed");
    let frame = list().rasterize_with(&mut scratch).unwrap();
    assert!(frame.damage.is_none(), "a new window is drawn whole");
    let fresh = list().rasterize().unwrap().pixels;
    assert!(frame.pixels.data_as_u8_slice() == fresh.data_as_u8_slice());
}

#[test]
fn row_pieces_reach_every_row_once_with_its_number_and_a_short_last_row() {
    // Large enough to share among the threads, small enough on one.
    for (rows, stride, last) in [(700usize, 1088usize, 1080usize), (3, 64, 40)] {
        let mut target = vec![0u8; (rows - 1) * stride + last];
        let bytes = target.len();
        super::in_row_pieces(&mut target, stride, bytes, &|first, piece| {
            for (k, line) in piece.chunks_mut(stride).enumerate() {
                assert!(line.len() == stride || line.len() == last);
                for byte in line.iter_mut() {
                    *byte = byte.wrapping_add(((first + k) % 251) as u8 + 1);
                }
            }
        });
        for (row, line) in target.chunks(stride).enumerate() {
            assert!(
                line.iter().all(|&b| b == (row % 251) as u8 + 1),
                "row {row}"
            );
        }
    }
}

#[test]
fn a_ring_on_a_control_that_clips_draws_outside_it_as_a_view_ring_does() {
    // The ring lies outside the box an editor or a control clips to: what it draws there
    // matches a view's.
    for ring in [
        "{outer:{width:2,color:'#008040'}}",
        "{outer:{width:2,offset:2,color:'#008040',offsetColor:'#ffffff'},inner:{width:1,color:'#203040'}}",
    ] {
        for scale in [1.0f32, 2.75] {
            let draw = |tag: &str| {
                let body = format!(
                    "h('view',{{style:{{width:'100%',height:'100%',backgroundColor:'#efe6db'}}}},\
                     h('{tag}',{{style:{{position:'absolute',left:45.3,top:34.6,width:150,height:44,\
                     borderRadius:8,borderWidth:1,borderColor:'#c0c4cc',backgroundColor:'#eef1f6',ring:{ring}}}}}))"
                );
                let module =
                    crate::session::tests::source(&format!("function render(){{return {body}}}"));
                let side = (240.0 * scale) as u16;
                ViewSession::new(&module)
                    .unwrap()
                    .layout(side, side, scale)
                    .unwrap()
                    .rasterize()
                    .unwrap()
                    .pixels
            };
            let view = draw("view");
            // Device rows and columns wholly outside the box, a pixel clear of its edge.
            let outside = |x: usize, y: usize| {
                let (x, y) = (x as f32 / scale, y as f32 / scale);
                let margin = 1.0 / scale;
                x < 45.3 - margin || x > 195.3 + margin || y < 34.6 - margin || y > 78.6 + margin
            };
            for tag in ["input", "checkbox", "switch"] {
                let clipped = draw(tag);
                let w = clipped.width() as usize;
                let (a, b) = (clipped.data_as_u8_slice(), view.data_as_u8_slice());
                let ring_pixels = (0..a.len() / 4)
                    .filter(|i| {
                        outside(i % w, i / w) && a[i * 4..i * 4 + 4] != [239, 230, 219, 255]
                    })
                    .count();
                assert!(ring_pixels > 0, "{tag} {ring} @{scale}x: the ring is drawn");
                let differing = (0..a.len() / 4)
                    .find(|i| outside(i % w, i / w) && a[i * 4..i * 4 + 4] != b[i * 4..i * 4 + 4]);
                assert!(
                    differing.is_none(),
                    "{tag} {ring} @{scale}x: pixel {differing:?} differs"
                );
            }
        }
    }
}

/// Per row of `shot` between `rows`, the coverage (0..=255 of black over white) of columns
/// `columns`.
fn ink_rows(
    shot: &Shot,
    rows: std::ops::Range<usize>,
    columns: std::ops::Range<usize>,
) -> Vec<Vec<u8>> {
    let w = usize::from(shot.pixels.width());
    rows.map(|y| {
        columns
            .clone()
            .map(|x| 255 - shot.rgba()[y * w + x][1])
            .collect()
    })
    .collect()
}

#[test]
fn a_thin_bar_cut_by_a_clip_at_its_middle_stays_a_straight_bar() {
    // 1.5 x 40 points, its left half outside the clip, at a fractional device scale.
    for scale in [1.0, 2.75, 3.0] {
        let shot = Shot::of(
            "h('view',{style:{width:120,height:120,backgroundColor:'#ffffff'}},\
             h('view',{style:{position:'absolute',left:10,top:10,width:40,height:60,overflow:'hidden'}},\
             h('view',{style:{position:'absolute',left:-0.75,top:5,width:1.5,height:40,backgroundColor:'#000000'}})))",
            scale,
        );
        let x = (10.0 * scale) as usize;
        let (top, bottom) = ((15.0 * scale).ceil() as usize, (55.0 * scale) as usize);
        let rows = ink_rows(&shot, top..bottom, x.saturating_sub(2)..x + 4);
        assert!(rows.iter().all(|row| *row == rows[0]), "@{scale}x {rows:?}");
        assert!(
            rows[0].iter().any(|c| *c > 200),
            "@{scale}x the bar shows: {:?}",
            rows[0]
        );
        assert!(
            rows[0][..2].iter().all(|c| *c == 0),
            "@{scale}x the clip cuts it: {:?}",
            rows[0]
        );
    }
}

/// An empty, focused one-line textarea with the editors' default corners and no padding, at
/// `left` with `field` styles, and its caret and content box.
fn edge_caret_field(scale: f32, left: f32, field: &str) -> (DisplayList, [f32; 4], [f32; 4]) {
    let module = crate::session::tests::source(&format!(
        "function render(){{return h('view',{{style:{{width:'100%',height:'100%',backgroundColor:'#ffffff'}}}},\
         h('textarea',{{placeholder:'    Write here',autoFocus:true,rows:1,style:{{position:'absolute',left:{left},top:20.4,width:100,padding:0,fontSize:16,color:'#000000',{field}}}}}))}}"
    ));
    let side = (120.0 * scale) as u16;
    let display = ViewSession::new(&module)
        .unwrap()
        .layout(side, side, scale)
        .unwrap();
    let (caret, content) = display
        .nodes
        .iter()
        .find_map(|node| {
            let geometry = node.input.as_ref()?.geometry.as_ref()?;
            Some((geometry.caret, geometry.content_bounds))
        })
        .unwrap();
    (display, caret, content)
}

/// Per row of the caret's height, the ink of the columns around it.
fn caret_rows(display: DisplayList, scale: f32, [x, y, w, h]: [f32; 4]) -> Vec<Vec<u8>> {
    let shot = Shot {
        pixels: display.rasterize().unwrap().pixels,
        scale,
    };
    let px = |v: f32| (v * scale) as usize;
    ink_rows(
        &shot,
        px(y) + 1..px(y + h) - 1,
        px(x).saturating_sub(1)..px(x + w) + 2,
    )
}

#[test]
fn a_clear_fields_caret_at_its_edge_is_a_straight_bar() {
    // Nothing paints the corners, a transparent border included: they cut nothing, so the
    // caret on the left edge stays whole.
    for field in [
        "backgroundColor:'#ffffff00'",
        "backgroundColor:'#ffffff00',borderWidth:1,borderColor:'#00000000'",
    ] {
        for (scale, left) in [(3.0, 0.0), (3.0, 16.33), (2.75, 0.0)] {
            let (display, caret, content) = edge_caret_field(scale, left, field);
            assert!(caret[0] >= content[0], "@{scale}x {field}: {caret:?}");
            let w = caret[2];
            let rows = caret_rows(display, scale, caret);
            assert!(
                rows.iter().all(|row| *row == rows[0]),
                "@{scale}x left {left} {field}: {rows:?}"
            );
            assert!(
                rows[0].iter().filter(|c| **c == 255).count() >= (w * scale) as usize - 1,
                "@{scale}x left {left} {field}: {:?}",
                rows[0]
            );
        }
    }
}

#[test]
fn a_filled_rounded_field_still_cuts_its_content_at_its_corners() {
    // A fill shows the corners, translucent or not: content stays inside them.
    for field in ["backgroundColor:'#eeeeee'", "backgroundColor:'#3366ff40'"] {
        let scale = 3.0;
        let (display, caret, _) = edge_caret_field(scale, 0.0, field);
        let field_box = display
            .nodes
            .iter()
            .find(|node| node.input.is_some())
            .unwrap()
            .bounds;
        assert!(
            display.commands.iter().any(|paint| matches!(
                paint,
                crate::scene::paint::Paint::Clip(clip) if clip.bounds == field_box && clip.radius > 0.0
            )),
            "{field}: the field's clip keeps its corners"
        );
        let rows = caret_rows(display, scale, caret);
        let ink = |row: &Vec<u8>| row.iter().map(|c| u32::from(*c)).sum::<u32>();
        let middle = ink(&rows[rows.len() / 2]);
        assert!(
            ink(&rows[0]) < middle && ink(&rows[rows.len() - 1]) < middle,
            "{field}: the corners cut the caret's ends: {rows:?}"
        );
    }
}
