//! The one place this crate parses an SVG icon, whoever made it.

use image::{ImageFormat, ImageReader};
use std::io::Cursor;
use std::sync::Arc;
use usvg::{ImageHrefResolver, ImageKind, Options, Tree};
use windows::Win32::System::Threading::{
    GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
};

/// The largest document an icon may be; sites' own are held to half of it.
const MAX_BYTES: usize = 1 << 20;
/// The most pixels a picture an icon embeds may unpack to: 64 MB of them.
const MAX_PIXELS: u64 = 4096 * 4096;

/// An icon may come from a web site or an lxapp, so no path in it is followed: usvg's own
/// resolver opens any, and opening a UNC path makes Windows contact that host.
pub(crate) fn parse(svg: &str) -> Result<Tree, String> {
    #[cfg(test)]
    if svg == ENDLESS {
        loop {
            std::thread::park();
        }
    }
    #[cfg(test)]
    if svg.contains(HOLDABLE) {
        drop(HOLD.lock());
    }
    if svg.len() > MAX_BYTES {
        return Err(format!("{} bytes are too many for an icon", svg.len()));
    }
    let options = Options {
        image_href_resolver: ImageHrefResolver {
            resolve_string: Box::new(|_, _| None),
            resolve_data: Box::new(|_, data, _| embedded(data)),
        },
        ..Options::default()
    };
    Ok(lingxia_view::svg::parse(svg.as_bytes(), &options)?)
}

/// An icon as `size` × `size` pixels with straight alpha, scaled to fit and centred.
#[cfg(feature = "shell-chrome")]
pub(crate) fn fitted(svg: &str, size: u32) -> Result<image::RgbaImage, String> {
    let tree = parse(svg).map_err(|err| format!("Failed to parse SVG icon: {err}"))?;
    let svg_size = tree.size();
    let max_side = svg_size.width().max(svg_size.height());
    if max_side <= 0.0 {
        return Err("SVG icon has an empty viewport".to_string());
    }
    let scale = size as f32 / max_side;
    let offset_x = (size as f32 - svg_size.width() * scale) / 2.0;
    let offset_y = (size as f32 - svg_size.height() * scale) / 2.0;
    let transform = usvg::Transform::from_row(scale, 0.0, 0.0, scale, offset_x, offset_y);
    let image = lingxia_view::svg::Picture::new(tree, transform, (size, size))
        .and_then(|picture| picture.draw_straight())
        .map_err(|err| format!("Failed to draw SVG icon: {err}"))?;
    // One that takes too much to draw above 256 pixels came back smaller.
    if image.width() != size {
        use image::imageops::{FilterType, resize};
        return Ok(resize(&image, size, size, FilterType::Triangle));
    }
    Ok(image)
}

/// The picture an icon embeds as `data:`, by its own header and not by what the icon calls it.
/// An SVG inside the SVG is left out: it may be compressed, and says nowhere how far it unpacks.
fn embedded(data: Arc<Vec<u8>>) -> Option<ImageKind> {
    let reader = ImageReader::new(Cursor::new(data.as_slice()))
        .with_guessed_format()
        .ok()?;
    let kind: fn(Arc<Vec<u8>>) -> ImageKind = match reader.format()? {
        ImageFormat::Png => ImageKind::PNG,
        ImageFormat::Jpeg => ImageKind::JPEG,
        ImageFormat::Gif => ImageKind::GIF,
        ImageFormat::WebP => ImageKind::WEBP,
        _ => return None,
    };
    let (width, height) = reader.into_dimensions().ok()?;
    (u64::from(width) * u64::from(height) <= MAX_PIXELS).then(|| kind(data.clone()))
}

/// Draws an icon on a thread of its own. Nothing can stop one that takes minutes, so it must hold
/// up neither the UI nor any other icon.
pub(crate) fn spawn(draw: impl FnOnce() + Send + 'static) {
    let spawned = std::thread::Builder::new()
        .name("lingxia-svg-icon".into())
        .spawn(move || {
            // SAFETY: this thread's own priority.
            let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL) };
            draw();
        });
    if let Err(err) = spawned {
        log::warn!("no thread to draw an SVG icon: {err}");
    }
}

/// An icon that never finishes drawing, under test.
#[cfg(test)]
pub(crate) const ENDLESS: &str = "<svg>test: never drawn</svg>";

/// An icon with this in it is not drawn while a test keeps what [`hold`] gave it.
#[cfg(test)]
pub(crate) const HOLDABLE: &str = "<!--test: holdable-->";
#[cfg(test)]
static HOLD: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(test)]
pub(crate) fn hold() -> std::sync::MutexGuard<'static, ()> {
    HOLD.lock().unwrap_or_else(|p| p.into_inner())
}
