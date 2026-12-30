//! Avoid rebuilding GPU filter passes for unchanged, self-contained HarmonyOS canvases.
use crate::scene::canvas::{Drawing, Inks, Item};
use crate::scene::image::Bitmap;
use kurbo::Affine;
use std::cell::RefCell;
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
    pixels: Weak<Pixmap>,
}

thread_local! {
    // Encoded scenes and ImageTextures own the pixels. Dropping the last
    // texture releases its allocation even when this thread goes idle.
    static TILES: RefCell<Vec<Tile>> = const { RefCell::new(Vec::new()) };
}

pub(super) fn pixels(
    drawing: &Arc<Drawing>,
    inks: &Arc<Inks>,
    images: &HashMap<String, Bitmap>,
    size: [f64; 2],
    transform: Affine,
    scale: f32,
) -> Option<Arc<Pixmap>> {
    let scale = f64::from(scale);
    let [a, b, c, d, _, _] = transform.as_coeffs();
    let extent = size.map(|x| x * scale);
    // Only drawings that already have their own layer can be flattened.
    // External images can change independently of the drawing and palette.
    if !drawing.isolates()
        || drawing.image_sources().len() > 16
        || [a, b, c, d] != [scale, 0.0, 0.0, scale]
        || extent
            .iter()
            .any(|v| v.fract() != 0.0 || !(1.0..=4096.0).contains(v))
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
        tiles.retain(|tile| tile.pixels.strong_count() > 0);
        if let Some(tile) = tiles.iter().find(|tile| {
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
        }) {
            return tile.pixels.upgrade();
        }
        let used: usize = tiles.iter().map(|tile| area(tile.extent)).sum();
        if tiles.len() >= MAX_TILES
            || used + area(extent) > MAX_PIXELS
            || !drawing
                .items()
                .any(|item| matches!(item, Item::Effects(Some(_))))
        {
            return None;
        }
        let sources = sources
            .iter()
            .map(|src| {
                let image = images.get(src)?;
                Some((Arc::downgrade(image.pixels()), image.source_size()))
            })
            .collect();
        let raster =
            crate::renderer::canvas_raster::rasterize_canvas(drawing, inks, images, size, scale);
        let pixels = Arc::new(raster.ok()?);
        tiles.push(Tile {
            drawing: Arc::downgrade(drawing),
            inks: inks.clone(),
            extent,
            scale,
            sources,
            pixels: Arc::downgrade(&pixels),
        });
        Some(pixels)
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
            pixels(&drawing, inks, images, [60.0; 2], Affine::IDENTITY, 1.0).unwrap()
        };
        let mut images = HashMap::new();
        let pending = render(&images, &inks);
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
        let loaded = render(&images, &inks);
        assert_eq!(rgb(&loaded, 8, 40), green);
        assert!(Arc::ptr_eq(&loaded, &render(&images, &inks)));
        let other = crate::scene::canvas::inks(&drawing, green, |_| Ok(green)).unwrap();
        assert!(!Arc::ptr_eq(&loaded, &render(&images, &other)));
        images.insert(source, Bitmap::from_rgba(1, 1, &[255; 4]));
        assert_eq!(rgb(&render(&images, &inks), 8, 40), [255; 4]);
        let weak = Arc::downgrade(&loaded);
        drop(loaded);
        assert!(weak.upgrade().is_none());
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
            .unwrap()
        };
        let first = render();
        assert!(Arc::ptr_eq(&first, &render()));
    }

    #[test]
    fn a_filtered_canvas_respects_layer_transform_and_live_texture_budgets() {
        let images = HashMap::new();
        let (plain, inks) = canvas(SHADOW);
        assert!(pixels(&plain, &inks, &images, [60.0; 2], Affine::IDENTITY, 1.0).is_none());
        let (drawing, inks) = canvas(&format!("{ISOLATE}{SHADOW}"));
        let draw = |side, map| pixels(&drawing, &inks, &images, [side; 2], map, 1.0);
        assert!(draw(60.0, Affine::rotate(0.3)).is_none());
        assert!(draw(60.5, Affine::IDENTITY).is_none());
        assert!(draw(1025.0, Affine::IDENTITY).is_none());
        let held = draw(1024.0, Affine::IDENTITY).unwrap();
        assert!(draw(60.0, Affine::IDENTITY).is_none());
        drop(held);
        let grid: Vec<_> = (0..MAX_TILES)
            .map(|i| draw(60.0 + i as f64, Affine::IDENTITY).unwrap())
            .collect();
        assert!(draw(90.0, Affine::IDENTITY).is_none());
        assert!(Arc::ptr_eq(
            &grid[0],
            &draw(60.0, Affine::IDENTITY).unwrap()
        ));
    }
}
