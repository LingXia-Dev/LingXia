//! The one place this crate parses an SVG icon, whoever made it.

use image::{ImageFormat, ImageReader};
use std::io::Cursor;
use std::sync::Arc;
use usvg::{ImageHrefResolver, ImageKind, Options, Tree};

/// The most pixels a picture an icon embeds may unpack to: 64 MB of them.
const MAX_PIXELS: u64 = 4096 * 4096;

/// An icon may come from a web site or an lxapp, so no path in it is followed: usvg's own
/// resolver opens any, and opening a UNC path makes Windows contact that host.
pub(crate) fn parse(svg: &str) -> Result<Tree, String> {
    let options = Options {
        image_href_resolver: ImageHrefResolver {
            resolve_string: Box::new(|_, _| None),
            resolve_data: Box::new(|_, data, _| embedded(data)),
        },
        ..Options::default()
    };
    Ok(lingxia_view::svg::parse(svg.as_bytes(), &options)?)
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
