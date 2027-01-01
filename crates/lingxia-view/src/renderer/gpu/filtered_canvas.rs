//! Avoid rebuilding GPU filter passes for unchanged, self-contained HarmonyOS canvases.
use crate::scene::canvas::{Drawing, Inks, Item};
use crate::scene::image::Bitmap;
use kurbo::Affine;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::{Arc, Weak};
use vello_gpu::Pixmap;

const MAX_PIXELS: usize = 1024 * 1024;
const MAX_TILES: usize = 16;

type ImageKey = (Weak<Pixmap>, [f64; 2]);

struct Tile {
    drawing: Weak<Drawing>,
    // The display list can rebuild an equivalent palette before the next frame.
    inks: Arc<Inks>,
    extent: [u16; 2],
    scale: f64,
    sources: Vec<Option<ImageKey>>,
    // The first encounter records only the inputs. An animation replaces the drawing on
    // each frame, so its one-off draws stay on the GPU.
    first_frame: u64,
    pixels: Option<Weak<Pixmap>>,
}

thread_local! {
    static FRAME: Cell<u64> = const { Cell::new(0) };
    // Encoded scenes and ImageTextures own the pixels. Dropping the last
    // texture releases its allocation even when this thread goes idle.
    static TILES: RefCell<Vec<Tile>> = const { RefCell::new(Vec::new()) };
}

// A frame can encode the same drawing for several damage rectangles.
pub(super) fn begin_frame() {
    FRAME.set(FRAME.get().wrapping_add(1));
}

pub(super) fn pixels(
    drawing: &Arc<Drawing>,
    inks: &Arc<Inks>,
    images: &HashMap<String, Bitmap>,
    size: [f64; 2],
    base: Affine,
    scale: f32,
) -> Option<Arc<Pixmap>> {
    let scale = f64::from(scale);
    let [a, b, c, d, x, y] = base.as_coeffs();
    let extent = size.map(|x| x * scale);
    // Only drawings that already have their own layer can be flattened.
    // External images can change independently of the drawing and palette.
    if !drawing.isolates()
        || drawing.image_sources().len() > 16
        || [a, b, c, d] != [scale, 0.0, 0.0, scale]
        || x.fract() != 0.0
        || y.fract() != 0.0
        || extent
            .iter()
            .any(|v| v.fract() != 0.0 || !(1.0..=f64::from(crate::viewport::MAX_SIDE)).contains(v))
    {
        return None;
    }
    let extent = extent.map(|v| v as u16);
    let area = |[w, h]: [u16; 2]| usize::from(w) * usize::from(h);
    if area(extent) > MAX_PIXELS {
        return None;
    }
    let sources = drawing.image_sources();
    TILES.with_borrow_mut(|tiles| {
        tiles.retain(|tile| match &tile.pixels {
            Some(pixels) => pixels.strong_count() > 0,
            None => tile.drawing.strong_count() > 0,
        });
        let matching = tiles.iter().position(|tile| {
            tile.extent == extent
                && tile.scale == scale
                && tile.drawing.as_ptr() == Arc::as_ptr(drawing)
                && sources.iter().zip(&tile.sources).all(|(src, prior)| {
                    match (images.get(src), prior) {
                        (None, None) => true,
                        (Some(image), Some((pixels, size))) => {
                            pixels.as_ptr() == Arc::as_ptr(image.pixels())
                                && *size == image.source_size()
                        }
                        _ => false,
                    }
                })
                && (Arc::ptr_eq(&tile.inks, inks) || tile.inks == *inks)
        });
        if let Some(pixels) = matching.and_then(|index| tiles[index].pixels.as_ref()) {
            return pixels.upgrade();
        }
        let used: usize = tiles
            .iter()
            .filter(|tile| tile.pixels.is_some())
            .map(|tile| area(tile.extent))
            .sum();
        if used + area(extent) > MAX_PIXELS {
            return None;
        }
        if let Some(index) = matching {
            if tiles[index].first_frame == FRAME.get() {
                return None;
            }
            let raster = crate::renderer::canvas_raster::rasterize_canvas(
                drawing, inks, images, size, scale,
            );
            let pixels = Arc::new(raster.ok()?);
            tiles[index].pixels = Some(Arc::downgrade(&pixels));
            return Some(pixels);
        }
        if !drawing
            .items()
            .any(|item| matches!(item, Item::Effects(Some(_))))
        {
            return None;
        }
        if tiles.len() == MAX_TILES {
            // Never evict a live texture to remember a first encounter.
            let oldest = tiles.iter().position(|tile| tile.pixels.is_none())?;
            tiles.remove(oldest);
        }
        let sources = sources
            .iter()
            .map(|src| {
                let image = images.get(src)?;
                Some((Arc::downgrade(image.pixels()), image.source_size()))
            })
            .collect();
        tiles.push(Tile {
            drawing: Arc::downgrade(drawing),
            inks: inks.clone(),
            extent,
            scale,
            sources,
            first_frame: FRAME.get(),
            pixels: None,
        });
        None
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::paint::Paint;

    fn canvas(paint: &str) -> (Arc<Drawing>, Arc<Inks>) {
        let source = crate::session::tests::source(&format!(
            "function render(){{return h('page',{{}},h('canvas',{{paint:ctx=>{{{paint}}},'aria-label':'Pad',style:{{width:60,height:60}}}}))}}"
        ));
        let mut page = crate::ViewSession::new(&source).unwrap();
        page.layout(240, 240, 1.0).unwrap();
        page.report_frame_events().unwrap();
        let frame = page.prepare_native(240, 240, 1.0, false, None, Ok).unwrap();
        frame
            .commands
            .iter()
            .find_map(|paint| match paint {
                Paint::Canvas { drawing, inks, .. } => Some((drawing.0.clone(), inks.clone())),
                _ => None,
            })
            .expect("canvas in display list")
    }

    const SHADOW: &str = "ctx.shadowColor='#0000ff';ctx.shadowOffsetX=16;ctx.fillStyle='#ff0000';ctx.fillRect(8,8,12,12)";
    const ISOLATE: &str = "ctx.putImageData(ctx.createImageData(1,1),0,0);";

    #[test]
    fn a_filtered_canvas_reuses_only_live_pixels_with_the_same_inputs() {
        let (drawing, inks) = canvas(&format!(
            "{ISOLATE}ctx.drawImage('public/p.png',0,32,16,16);{SHADOW}"
        ));
        let render = |images: &HashMap<String, Bitmap>, inks: &Arc<Inks>| {
            pixels(&drawing, inks, images, [60.0; 2], Affine::IDENTITY, 1.0)
        };
        let mut images = HashMap::new();
        assert!(render(&images, &inks).is_none());
        begin_frame();
        let pending = render(&images, &inks).unwrap();
        let rgb = |pixels: &Pixmap, x: usize, y: usize| {
            let at: usize = (60 * y + x) * 4;
            pixels.data_as_u8_slice()[at..at + 4].to_vec()
        };
        assert_eq!(rgb(&pending, 12, 12), [255, 0, 0, 255]);
        assert_eq!(rgb(&pending, 28, 12), [0, 0, 255, 255]);
        assert_eq!(rgb(&pending, 8, 40), [0; 4]);
        let source = drawing.image_sources()[0].clone();
        let green = [0, 255, 0, 255];
        images.insert(source.clone(), Bitmap::from_rgba(1, 1, &green));
        assert!(render(&images, &inks).is_none());
        begin_frame();
        let loaded = render(&images, &inks).unwrap();
        assert_eq!(rgb(&loaded, 8, 40), green);
        assert!(Arc::ptr_eq(&loaded, &render(&images, &inks).unwrap()));
        let other = crate::scene::canvas::inks(&drawing, green, |_| Ok(green)).unwrap();
        assert!(render(&images, &other).is_none());
        begin_frame();
        assert!(!Arc::ptr_eq(&loaded, &render(&images, &other).unwrap()));
        images.insert(source, Bitmap::from_rgba(1, 1, &[255; 4]));
        assert!(render(&images, &inks).is_none());
        begin_frame();
        assert_eq!(rgb(&render(&images, &inks).unwrap(), 8, 40), [255; 4]);
        let weak = Arc::downgrade(&loaded);
        drop(loaded);
        assert!(weak.upgrade().is_none());
    }

    #[test]
    fn changing_drawings_stay_on_the_gpu_until_one_repeats() {
        let images = HashMap::new();
        let frames = [0, 1, 2].map(|x| canvas(&format!("{ISOLATE}ctx.translate({x},0);{SHADOW}")));
        let draw = |i: usize| {
            let (drawing, inks) = &frames[i];
            pixels(drawing, inks, &images, [60.0; 2], Affine::IDENTITY, 1.0)
        };
        for i in 0..frames.len() {
            begin_frame();
            assert!(draw(i).is_none());
            assert!(draw(i).is_none());
        }
        begin_frame();
        let held = draw(2).unwrap();
        assert!(Arc::ptr_eq(&held, &draw(2).unwrap()));
    }

    #[test]
    fn a_canvas_must_land_on_whole_device_pixels_even_on_a_cache_hit() {
        let (drawing, inks) = canvas(&format!("{ISOLATE}{SHADOW}"));
        let images = HashMap::new();
        let draw = |x, y| {
            let base = Affine::scale(2.0) * Affine::translate((x, y));
            pixels(&drawing, &inks, &images, [60.0; 2], base, 2.0)
        };
        assert!(draw(0.25, 0.0).is_none());
        assert!(draw(0.0, -0.25).is_none());
        begin_frame();
        assert!(draw(0.5, -0.5).is_none());
        begin_frame();
        let held = draw(0.0, 0.0).unwrap();
        assert!(draw(0.25, 0.0).is_none());
        assert!(draw(0.0, -0.25).is_none());
        assert!(Arc::ptr_eq(&held, &draw(1.5, 0.0).unwrap()));
    }

    #[test]
    fn one_off_sizes_cannot_evict_live_pixels_or_build_an_unbounded_history() {
        let (drawing, inks) = canvas(&format!("{ISOLATE}{SHADOW}"));
        let images = HashMap::new();
        let draw = |side| pixels(&drawing, &inks, &images, [side; 2], Affine::IDENTITY, 1.0);
        assert!(draw(60.0).is_none());
        begin_frame();
        let held = draw(60.0).unwrap();
        for side in 61..61 + MAX_TILES {
            assert!(draw(side as f64).is_none());
        }
        begin_frame();
        assert!(draw(61.0).is_none());
        assert!(Arc::ptr_eq(&held, &draw(60.0).unwrap()));
        begin_frame();
        assert!(draw(61.0).is_some());
    }

    #[test]
    fn rebuilding_the_same_palette_does_not_displace_a_full_budget_canvas() {
        let (drawing, _) = canvas(&format!("{ISOLATE}{SHADOW}"));
        let render = || {
            let inks = crate::scene::canvas::inks(&drawing, [0; 4], |_| Ok([0; 4])).unwrap();
            pixels(
                &drawing,
                &inks,
                &HashMap::new(),
                [1024.0; 2],
                Affine::IDENTITY,
                1.0,
            )
        };
        assert!(render().is_none());
        begin_frame();
        let first = render().unwrap();
        assert!(Arc::ptr_eq(&first, &render().unwrap()));
    }

    #[test]
    fn a_filtered_canvas_respects_layer_transform_and_live_texture_budgets() {
        let images = HashMap::new();
        let (plain, inks) = canvas(SHADOW);
        let (drawing, palette) = canvas(&format!("{ISOLATE}{SHADOW}"));
        let draw = |side, map| pixels(&drawing, &palette, &images, [side; 2], map, 1.0);
        for _ in 0..2 {
            begin_frame();
            assert!(pixels(&plain, &inks, &images, [60.0; 2], Affine::IDENTITY, 1.0).is_none());
            assert!(draw(60.0, Affine::rotate(0.3)).is_none());
            assert!(draw(60.5, Affine::IDENTITY).is_none());
            assert!(draw(1025.0, Affine::IDENTITY).is_none());
        }
        assert!(draw(60.0, Affine::IDENTITY).is_none());
        assert!(draw(1024.0, Affine::IDENTITY).is_none());
        begin_frame();
        let held = draw(1024.0, Affine::IDENTITY).unwrap();
        assert!(draw(60.0, Affine::IDENTITY).is_none());
        drop(held);
        let grid: Vec<_> = (0..MAX_TILES)
            .map(|i| {
                let side = 60.0 + i as f64;
                if i > 0 {
                    assert!(draw(side, Affine::IDENTITY).is_none());
                }
                begin_frame();
                draw(side, Affine::IDENTITY).unwrap()
            })
            .collect();
        assert!(draw(90.0, Affine::IDENTITY).is_none());
        assert!(draw(90.0, Affine::IDENTITY).is_none());
        assert!(Arc::ptr_eq(
            &grid[0],
            &draw(60.0, Affine::IDENTITY).unwrap()
        ));
    }
}
