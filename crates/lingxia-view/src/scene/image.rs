//! Worker-side bitmap decoding and shared CPU/GPU image geometry. No resource IO.
use crate::pixmap::Pixmap;
use ::image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits};
use std::{io::Cursor, sync::Arc};

pub const MAX_DIMENSION: u32 = 4096;
pub const MAX_PIXELS: u64 = 4 * 1024 * 1024;
pub const MAX_SOURCE_PIXELS: u64 = 12 * 1024 * 1024;
const FORMATS: &str = "use PNG, JPEG, WebP, GIF or SVG";

/// Why a picture did not load: what `<image onError>` hears.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImageError {
    pub code: ImageErrorCode,
    pub message: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageErrorCode {
    /// Refused or unresolvable: a source the page may not load.
    Source,
    NotFound,
    Network,
    /// Past the encoded, decoded or visible size limit.
    TooLarge,
    Format,
    Decode,
}

impl ImageErrorCode {
    const ALL: [Self; 6] = [
        Self::Source,
        Self::NotFound,
        Self::Network,
        Self::TooLarge,
        Self::Format,
        Self::Decode,
    ];

    /// The framework code: distinct per variant, so a loader's `E_*: message` names one.
    pub fn code(self) -> &'static str {
        match self {
            Self::Source => "E_INVALID_ARG",
            Self::NotFound => "E_NOT_FOUND",
            Self::Network => "E_NETWORK",
            Self::TooLarge => "E_QUOTA",
            Self::Format => "E_NOT_SUPPORTED",
            Self::Decode => "E_INVALID_DATA",
        }
    }

    /// The registered `reason`, where the code alone does not say what to do.
    pub fn reason(self) -> Option<&'static str> {
        match self {
            Self::Source => Some("sourceInvalid"),
            Self::NotFound | Self::Network => None,
            Self::TooLarge => Some("imageTooLarge"),
            Self::Format => Some("imageFormatUnsupported"),
            Self::Decode => Some("imageDecodeFailed"),
        }
    }
}

impl ImageError {
    pub fn new(code: ImageErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    /// A loader's failure, `E_*: message`; one without such a code is a source the page
    /// cannot load.
    pub fn from_loader(text: &str) -> Self {
        let coded = text.split_once(": ").and_then(|(code, message)| {
            ImageErrorCode::ALL
                .into_iter()
                .find(|known| known.code() == code)
                .map(|code| Self::new(code, message))
        });
        coded.unwrap_or_else(|| Self::new(ImageErrorCode::Source, text))
    }

    /// The `onError` payload: an `LxError`'s `{ code, reason?, message }`.
    pub fn payload(&self) -> String {
        let mut payload = serde_json::json!({ "code": self.code.code(), "message": self.message });
        if let Some(reason) = self.code.reason() {
            payload["reason"] = reason.into();
        }
        payload.to_string()
    }
}

impl std::fmt::Display for ImageError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code.code(), self.message)
    }
}

impl From<ImageError> for String {
    fn from(error: ImageError) -> Self {
        error.to_string()
    }
}

/// A decode size: the painted box in device pixels, each side rounded up to a
/// half-octave step from 64 to [`MAX_DIMENSION`], so small layout changes reuse a decode.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize)]
pub struct Bucket {
    pub width: u32,
    pub height: u32,
}

impl Bucket {
    /// The source at its own size, within [`MAX_PIXELS`].
    pub const FULL: Self = Self {
        width: u32::MAX,
        height: u32::MAX,
    };

    pub fn of(width: f32, height: f32) -> Self {
        Self {
            width: step(width),
            height: step(height),
        }
    }
    pub fn covers(self, other: Self) -> bool {
        self.width >= other.width && self.height >= other.height
    }
    pub fn union(self, other: Self) -> Self {
        Self {
            width: self.width.max(other.width),
            height: self.height.max(other.height),
        }
    }
}

fn step(extent: f32) -> u32 {
    let mut step = 64.0_f64;
    while step < f64::from(extent) && step < f64::from(MAX_DIMENSION) {
        step *= std::f64::consts::SQRT_2;
    }
    (step.round() as u32).min(MAX_DIMENSION)
}

/// Decoded pixels are immutable and premultiplied, shared by reference frames.
#[derive(Clone, Debug)]
pub struct Bitmap {
    pixels: Arc<Pixmap>,
    /// Decoded size over source size.
    scale: f64,
    /// Oriented source size.
    source: [u32; 2],
    /// No larger decode exists: the source or the pixel budget bounded this one.
    best: bool,
    /// The size an SVG was asked for, where that took too much memory or time.
    fewer_than: Option<[u32; 2]>,
}

impl PartialEq for Bitmap {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.pixels, &other.pixels)
    }
}
impl Eq for Bitmap {}

impl Bitmap {
    /// Whether both hold the same decoded pixels.
    pub(crate) fn same_pixels(&self, other: &Bitmap) -> bool {
        Arc::ptr_eq(&self.pixels, &other.pixels)
    }

    pub(crate) fn from_pixels(pixels: Pixmap) -> Self {
        let source = [u32::from(pixels.width()), u32::from(pixels.height())];
        Self {
            pixels: Arc::new(pixels),
            scale: 1.0,
            source,
            best: true,
            fewer_than: None,
        }
    }
    /// Unpremultiplied RGBA, `width` × `height`, as `ImageData` carries it.
    pub(crate) fn from_rgba(width: u16, height: u16, rgba: &[u8]) -> Self {
        Self::from_pixels(Pixmap::from_parts(
            rgba.to_vec(),
            width,
            height,
            vello_common::pixmap::PixelMetadata {
                may_have_transparency: true,
                alpha_type: peniko::ImageAlphaType::Alpha,
            },
        ))
    }

    /// Premultiplied RGBA rows, `width` × `height`, as a platform bitmap holds them.
    pub(crate) fn from_premultiplied(width: u16, height: u16, rgba: Vec<u8>) -> Self {
        Self::from_pixels(Pixmap::from_parts(
            rgba,
            width,
            height,
            vello_common::pixmap::PixelMetadata {
                may_have_transparency: true,
                alpha_type: peniko::ImageAlphaType::AlphaPremultiplied,
            },
        ))
    }
    /// The host supplies authorized bytes; call off the UI thread.
    pub fn decode(bytes: &[u8]) -> Result<Self, ImageError> {
        Self::decode_to(bytes, Bucket::FULL)
    }
    /// Decode no larger than a `bucket` box needs to draw without upsampling.
    pub fn decode_to(bytes: &[u8], bucket: Bucket) -> Result<Self, ImageError> {
        Self::decode_when(bytes, bucket, || Ok(()))
    }
    /// [`Self::decode_to`], but an SVG that takes much memory or time to draw asks `large` first.
    pub(crate) fn decode_when(
        bytes: &[u8],
        bucket: Bucket,
        large: impl FnOnce() -> Result<(), ImageError>,
    ) -> Result<Self, ImageError> {
        if bytes.is_empty() {
            return Err(ImageError::new(
                ImageErrorCode::Decode,
                "the image is empty",
            ));
        }
        if bytes.len() > crate::protocol::limits::IMAGE_BYTES {
            return Err(ImageError::new(
                ImageErrorCode::TooLarge,
                format!(
                    "the image is {} bytes; the limit is {}",
                    bytes.len(),
                    crate::protocol::limits::IMAGE_BYTES
                ),
            ));
        }
        if is_svg(bytes) {
            return Self::rasterize_svg(bytes, bucket, large);
        }
        let (mut decoded, _) = decode_raster(bytes)?;
        let (width, height) = (f64::from(decoded.width()), f64::from(decoded.height()));
        // Keep UHD sources useful without increasing the retained texture budget.
        let budget = (MAX_PIXELS as f64 / (width * height)).sqrt();
        let fit = need(bucket, [width, height]);
        let scale = budget.min(fit).min(1.0);
        let source = [decoded.width(), decoded.height()];
        if scale < 1.0 {
            decoded = decoded.resize_exact(
                ((decoded.width() as f64 * scale).floor() as u32).max(1),
                ((decoded.height() as f64 * scale).floor() as u32).max(1),
                ::image::imageops::FilterType::Triangle,
            );
        }
        let has_alpha = decoded.color().has_alpha();
        let rgba = decoded.into_rgba8();
        let mut pixels = Pixmap::new(rgba.width() as u16, rgba.height() as u16);
        if !has_alpha {
            pixels.data_as_u8_slice_mut().copy_from_slice(rgba.as_raw());
            // Lets the CPU rasterizer skip blending and cull what the image covers.
            pixels.set_may_have_transparency(false);
        } else {
            for (source, target) in rgba
                .as_raw()
                .as_chunks::<4>()
                .0
                .iter()
                .zip(pixels.data_as_u8_slice_mut().as_chunks_mut::<4>().0)
            {
                match source[3] {
                    255 => target.copy_from_slice(source),
                    0 => target.copy_from_slice(&[0; 4]),
                    alpha => {
                        let alpha16 = u16::from(alpha);
                        target[0] = ((u16::from(source[0]) * alpha16 + 127) / 255) as u8;
                        target[1] = ((u16::from(source[1]) * alpha16 + 127) / 255) as u8;
                        target[2] = ((u16::from(source[2]) * alpha16 + 127) / 255) as u8;
                        target[3] = alpha;
                    }
                }
            }
        }
        Ok(Self {
            pixels: Arc::new(pixels),
            scale,
            source,
            // Pixels bounded by the source or the budget serve every larger box too.
            best: fit >= budget.min(1.0),
            fewer_than: None,
        })
    }

    /// Vectors draw any box sharply, so the decode follows the box up as well as down,
    /// within [`MAX_PIXELS`]; `FULL` is the document's own size.
    fn rasterize_svg(
        bytes: &[u8],
        bucket: Bucket,
        large: impl FnOnce() -> Result<(), ImageError>,
    ) -> Result<Self, ImageError> {
        use resvg::{tiny_skia, usvg};
        let options = usvg::Options {
            image_href_resolver: usvg::ImageHrefResolver {
                resolve_data: Box::new(|_, _, _| None),
                resolve_string: Box::new(|_, _| None),
            },
            ..usvg::Options::default()
        };
        let tree = crate::svg::parse(bytes, &options)?;
        let size = tree.size();
        let (width, height) = (f64::from(size.width()), f64::from(size.height()));
        if !(width >= 1.0 && height >= 1.0) {
            return Err(ImageError::new(
                ImageErrorCode::Decode,
                "the SVG has no size",
            ));
        }
        let fit = need(bucket, [width, height]);
        let budget = (MAX_PIXELS as f64 / (width * height))
            .sqrt()
            .min(f64::from(MAX_DIMENSION) / width.max(height));
        let mut scale = fit.min(budget);
        let asked = [
            ((width * scale).round() as u32).clamp(1, MAX_DIMENSION),
            ((height * scale).round() as u32).clamp(1, MAX_DIMENSION),
        ];
        let at = tiny_skia::Transform::from_scale(
            asked[0] as f32 / size.width(),
            asked[1] as f32 / size.height(),
        );
        let picture = crate::svg::Picture::new(tree, at, asked.into())?;
        if picture.large() {
            large()?;
        }
        let canvas = picture.draw()?;
        let target = [canvas.width(), canvas.height()];
        // Drawn smaller, it takes too much for any larger box as well.
        let smaller = target != asked;
        if smaller {
            scale = (f64::from(target[0]) / width).min(f64::from(target[1]) / height);
        }
        // Both are premultiplied RGBA8.
        let mut pixels = Pixmap::new(target[0] as u16, target[1] as u16);
        pixels.data_as_u8_slice_mut().copy_from_slice(canvas.data());
        Ok(Self {
            pixels: Arc::new(pixels),
            scale,
            source: [width.ceil() as u32, height.ceil() as u32],
            best: smaller || fit >= budget,
            fewer_than: smaller.then_some(asked),
        })
    }

    pub fn pixels(&self) -> &Arc<Pixmap> {
        &self.pixels
    }

    /// The source's own size, which a decode may have scaled down from.
    pub(crate) fn source_size(&self) -> [f64; 2] {
        self.source.map(f64::from)
    }
    /// What to say where an SVG was drawn with fewer pixels than asked for.
    pub(crate) fn fewer_pixels(&self) -> Option<String> {
        self.fewer_than.map(|[width, height]| {
            format!(
                "drawn at {}×{} instead of {width}×{height}: it takes too much memory or time; use fewer or smaller filters, masks and patterns",
                self.pixels.width(),
                self.pixels.height()
            )
        })
    }
    /// Whether these pixels draw any box in `bucket` without upsampling.
    pub fn serves(&self, bucket: Bucket) -> bool {
        self.best || self.scale >= need(bucket, self.source.map(f64::from))
    }
    /// Whether `other` serves every box these pixels serve.
    pub(crate) fn superseded_by(&self, other: &Self) -> bool {
        other.best || (!self.best && other.scale >= self.scale)
    }
    pub fn byte_len(&self) -> usize {
        usize::from(self.pixels.width()) * usize::from(self.pixels.height()) * 4
    }
}

/// The source scale a `bucket` box needs under any fit: cover's, the larger ratio; `FULL`
/// needs the source's own size.
fn need(bucket: Bucket, [width, height]: [f64; 2]) -> f64 {
    if bucket == Bucket::FULL {
        return 1.0;
    }
    (f64::from(bucket.width) / width).max(f64::from(bucket.height) / height)
}

/// SVG is text, so it is recognised by its root element rather than a signature.
/// A PNG, JPEG, WebP or GIF (first frame) at its full size, within the decode limits, with its EXIF
/// orientation applied; and whether it carries an ICC profile other than sRGB, which no decode applies.
pub(crate) fn decode_raster(bytes: &[u8]) -> Result<(DynamicImage, bool), ImageError> {
    if bytes.is_empty() {
        return Err(ImageError::new(
            ImageErrorCode::Decode,
            "the image is empty",
        ));
    }
    if bytes.len() > crate::protocol::limits::IMAGE_BYTES {
        return Err(ImageError::new(
            ImageErrorCode::TooLarge,
            format!(
                "the image is {} bytes; the limit is {}",
                bytes.len(),
                crate::protocol::limits::IMAGE_BYTES
            ),
        ));
    }
    let format = ::image::guess_format(bytes).map_err(|_| {
        ImageError::new(
            ImageErrorCode::Format,
            format!("this image format is not supported; {FORMATS}"),
        )
    })?;
    // Feature unification must not silently broaden the accepted formats.
    // GIF decodes its first frame; animation is not supported.
    if !matches!(
        format,
        ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::WebP | ImageFormat::Gif
    ) {
        return Err(ImageError::new(
            ImageErrorCode::Format,
            format!("{format:?} is not supported; {FORMATS}"),
        ));
    }
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_DIMENSION);
    limits.max_image_height = Some(MAX_DIMENSION);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(image_error)?;
    let (width, height) = decoder.dimensions();
    if width == 0 || height == 0 {
        return Err(ImageError::new(
            ImageErrorCode::Decode,
            "the image has no pixels",
        ));
    }
    if u64::from(width) * u64::from(height) > MAX_SOURCE_PIXELS {
        return Err(ImageError::new(
            ImageErrorCode::TooLarge,
            format!("the image is {width}×{height}; the limit is {MAX_SOURCE_PIXELS} pixels"),
        ));
    }
    let orientation = decoder.orientation().map_err(image_error)?;
    let profiled = decoder
        .icc_profile()
        .ok()
        .flatten()
        .is_some_and(|icc| !icc.windows(4).any(|w| w == b"sRGB"));
    let mut decoded = DynamicImage::from_decoder(decoder).map_err(image_error)?;
    decoded.apply_orientation(orientation);
    Ok((decoded, profiled))
}

fn is_svg(bytes: &[u8]) -> bool {
    let head = &bytes[..bytes.len().min(1024)];
    let head = head.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(head);
    let start = head
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .unwrap_or(head.len());
    let head = &head[start..];
    head.starts_with(b"<svg")
        || ((head.starts_with(b"<?xml")
            || head.starts_with(b"<!--")
            || head.starts_with(b"<!DOCTYPE"))
            && head.windows(4).any(|w| w == b"<svg"))
}

fn image_error(error: impl std::fmt::Display) -> ImageError {
    ImageError::new(ImageErrorCode::Decode, error.to_string())
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Fit {
    #[default]
    Cover,
    Contain,
    Fill,
    /// At its own size, one texel per device pixel, clipped by the box: a web view's capture
    /// taken at another box size shows unscaled until one at the new size lands.
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    Natural,
    /// At its own size from the top-left, this many thousandths of a pixel per unit, clipped by
    /// the box: a WebGPU canvas's buffer at its canvas's scale, a pixel per device pixel when that
    /// is the device's (D1), never scaled to the box.
    #[cfg_attr(not(feature = "gpu"), allow(dead_code))]
    Pixels(u16),
}

/// Image rectangle aligned at `position` box fractions; the caller clips to the node bounds.
pub fn placement(
    size: [u16; 2],
    bounds: [f32; 4],
    fit: Fit,
    position: [f32; 2],
) -> Result<[f32; 4], String> {
    placement_at(size, bounds, fit, position, 1.0)
}

/// [`placement`] where `texels` source pixels make one unit of `bounds` (the display scale),
/// which only [`Fit::Natural`] reads.
pub fn placement_at(
    size: [u16; 2],
    bounds: [f32; 4],
    fit: Fit,
    position: [f32; 2],
    texels: f32,
) -> Result<[f32; 4], String> {
    if size.contains(&0)
        || !bounds.iter().all(|value| value.is_finite())
        || bounds[2] < 0.0
        || bounds[3] < 0.0
    {
        return Err("VIEW_IMAGE: invalid image geometry".into());
    }
    let [x, y, width, height] = bounds.map(f64::from);
    let [iw, ih] = size.map(f64::from);
    let (w, h) = match fit {
        Fit::Fill => (width, height),
        // A wrong picture early is worse than the right one late: an old capture keeps its
        // own size, cropped by a smaller box, never scaled.
        Fit::Natural if texels > 0.0 => (iw / f64::from(texels), ih / f64::from(texels)),
        Fit::Natural => return Err("VIEW_IMAGE: invalid image geometry".into()),
        Fit::Pixels(milli) if milli > 0 => {
            let per = f64::from(milli) / 1000.0;
            (iw / per, ih / per)
        }
        Fit::Pixels(_) => return Err("VIEW_IMAGE: invalid image geometry".into()),
        _ => {
            let scale = if fit == Fit::Cover {
                (width / iw).max(height / ih)
            } else {
                (width / iw).min(height / ih)
            };
            (iw * scale, ih * scale)
        }
    };
    let placed = [
        (x + (width - w) * f64::from(position[0])) as f32,
        (y + (height - h) * f64::from(position[1])) as f32,
        w as f32,
        h as f32,
    ];
    if !placed.iter().all(|value| value.is_finite()) {
        return Err("VIEW_IMAGE: image geometry overflow".into());
    }
    Ok(placed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::image::{
        ImageEncoder,
        codecs::{jpeg::JpegEncoder, png::PngEncoder},
    };

    fn png(width: u32, height: u32, pixels: &[u8]) -> Vec<u8> {
        let mut bytes = Vec::new();
        PngEncoder::new(&mut bytes)
            .write_image(pixels, width, height, ::image::ExtendedColorType::Rgba8)
            .unwrap();
        bytes
    }

    #[test]
    fn a_natural_fit_keeps_an_old_capture_at_its_own_size_in_a_resized_box() {
        // A 300x600 px capture at scale 3 is 100x200 pt, whatever the box became.
        for bounds in [[10.0, 20.0, 100.0, 400.0], [10.0, 20.0, 120.0, 120.0]] {
            assert_eq!(
                placement_at([300, 600], bounds, Fit::Natural, [0.0, 0.0], 3.0).unwrap(),
                [10.0, 20.0, 100.0, 200.0]
            );
        }
        // One that covers a smaller box keeps its size too; the box clips it.
        assert_eq!(
            placement_at(
                [300, 600],
                [10.0, 20.0, 50.0, 120.0],
                Fit::Natural,
                [0.0, 0.0],
                3.0
            )
            .unwrap(),
            [10.0, 20.0, 100.0, 200.0]
        );
        assert!(placement_at([300, 600], [0.0; 4], Fit::Natural, [0.0, 0.0], 0.0).is_err());
    }

    /// D1: a WebGPU canvas's buffer shows a pixel per device pixel from the box's top-left, an
    /// edge pixel cropped or left when the engine's own rounding is a pixel off, never scaled.
    #[test]
    fn a_gpu_canvas_shows_its_buffer_one_to_one_from_the_top_left() {
        // A 100.5 x 50.3 pt box at scale 2: three floors to 201 x 100 px, Pixi rounds to 201 x 101.
        let bounds = [10.0, 20.0, 100.5, 50.3];
        for (size, shown) in [([201, 100], [100.5, 50.0]), ([201, 101], [100.5, 50.5])] {
            assert_eq!(
                placement_at(size, bounds, Fit::Pixels(2000), [0.0, 0.0], 3.0).unwrap(),
                [10.0, 20.0, shown[0], shown[1]],
                "its own scale, not the display's; the box clips what is over"
            );
        }
        // `maxScale` 2 on a 3x screen: 1.5 device pixels a buffer pixel, still from the top-left.
        assert_eq!(
            placement_at(
                [200, 100],
                [0.0, 0.0, 100.0, 50.0],
                Fit::Pixels(2000),
                [0.5, 0.5],
                3.0
            )
            .unwrap(),
            [0.0, 0.0, 100.0, 50.0]
        );
        assert!(placement_at([2, 2], [0.0; 4], Fit::Pixels(0), [0.0, 0.0], 1.0).is_err());
    }

    #[test]
    fn png_alpha_is_premultiplied_and_shared_without_copying() {
        let bitmap = Bitmap::decode(&png(2, 1, &[200, 100, 50, 128, 255, 100, 10, 0])).unwrap();
        assert_eq!(
            bitmap.pixels.data_as_u8_slice(),
            &[100, 50, 25, 128, 0, 0, 0, 0]
        );
        assert_eq!(bitmap.byte_len(), 8);
        assert!(Arc::ptr_eq(bitmap.pixels(), bitmap.clone().pixels()));
    }

    #[test]
    fn jpeg_orientation_is_applied_before_layout() {
        let mut jpeg = Vec::new();
        JpegEncoder::new(&mut jpeg)
            .encode(
                &[200, 30, 10, 10, 30, 200],
                1,
                2,
                ::image::ExtendedColorType::Rgb8,
            )
            .unwrap();
        // EXIF orientation 6: rotate a portrait image clockwise.
        let exif = b"Exif\0\0II\x2a\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0";
        let mut tagged = jpeg[..2].to_vec();
        tagged.extend([0xff, 0xe1]);
        tagged.extend(((exif.len() + 2) as u16).to_be_bytes());
        tagged.extend(exif);
        tagged.extend(&jpeg[2..]);
        let bitmap = Bitmap::decode(&tagged).unwrap();
        assert_eq!((bitmap.pixels.width(), bitmap.pixels.height()), (2, 1));
        assert!(
            bitmap
                .pixels
                .data_as_u8_slice()
                .as_chunks::<4>()
                .0
                .iter()
                .all(|p| p[3] == 255)
        );
    }

    fn center(bitmap: &Bitmap) -> [u8; 4] {
        let pixmap = &bitmap.pixels;
        let (w, h) = (pixmap.width() as usize, pixmap.height() as usize);
        let at = ((h / 2) * w + w / 2) * 4;
        pixmap.data_as_u8_slice()[at..at + 4].try_into().unwrap()
    }

    #[test]
    fn webp_lossy_and_lossless_and_the_first_gif_frame_decode() {
        let lossy = Bitmap::decode(include_bytes!("tests/images/red-lossy.webp")).unwrap();
        assert_eq!((lossy.pixels.width(), lossy.pixels.height()), (16, 12));
        let [r, g, b, a] = center(&lossy);
        assert!(
            r > 230 && g < 30 && b < 30 && a == 255,
            "lossy red: {r},{g},{b},{a}"
        );

        let mut lossless = Vec::new();
        ::image::codecs::webp::WebPEncoder::new_lossless(&mut lossless)
            .write_image(
                &[0, 0, 255, 128].repeat(6),
                3,
                2,
                ::image::ExtendedColorType::Rgba8,
            )
            .unwrap();
        let decoded = Bitmap::decode(&lossless).unwrap();
        assert_eq!(center(&decoded), [0, 0, 128, 128], "premultiplied like PNG");

        let gif = Bitmap::decode(include_bytes!("tests/images/red-blue.gif")).unwrap();
        let [r, _, b, _] = center(&gif);
        assert!(r > 230 && b < 30, "the first frame is red: {r},{b}");
    }

    #[test]
    fn webp_and_gif_decode_to_the_painted_size() {
        let mut lossless = Vec::new();
        ::image::codecs::webp::WebPEncoder::new_lossless(&mut lossless)
            .write_image(
                &[200; 512 * 512 * 4],
                512,
                512,
                ::image::ExtendedColorType::Rgba8,
            )
            .unwrap();
        let small = Bitmap::decode_to(&lossless, Bucket::of(64.0, 64.0)).unwrap();
        assert!(small.pixels.width() < 512 && small.pixels.width() >= 64);
        let mut gif = Vec::new();
        {
            let mut encoder = ::image::codecs::gif::GifEncoder::new(&mut gif);
            encoder
                .encode(
                    &[90; 512 * 512 * 4],
                    512,
                    512,
                    ::image::ExtendedColorType::Rgba8,
                )
                .unwrap();
        }
        let small = Bitmap::decode_to(&gif, Bucket::of(64.0, 64.0)).unwrap();
        assert!(small.pixels.width() < 512 && small.pixels.width() >= 64);
    }

    #[test]
    fn malformed_unsupported_and_oversized_images_fail_with_their_code() {
        let code = |bytes: &[u8]| Bitmap::decode(bytes).unwrap_err().code;
        assert_eq!(code(&[]), ImageErrorCode::Decode);
        assert_eq!(code(b"GIF89a"), ImageErrorCode::Decode);
        for unsupported in [&b"not an image"[..], b"BM\0\0\0\0\0\0\0\0\0\0\0\0"] {
            let error = Bitmap::decode(unsupported).unwrap_err();
            assert_eq!(error.code, ImageErrorCode::Format);
            assert!(error.message.ends_with(FORMATS), "{error}");
        }
        assert_eq!(
            code(&vec![0; crate::protocol::limits::IMAGE_BYTES + 1]),
            ImageErrorCode::TooLarge
        );
        assert!(
            Bitmap::decode(&png(
                MAX_DIMENSION + 1,
                1,
                &vec![0; (MAX_DIMENSION as usize + 1) * 4]
            ))
            .is_err()
        );
        let bytes = png(2, 1, &[0; 8]);
        assert!(Bitmap::decode(&bytes[..bytes.len() / 2]).is_err());
        let too_many_pixels = png(4096, 3073, &vec![0; 4096 * 3073 * 4]);
        assert_eq!(code(&too_many_pixels), ImageErrorCode::TooLarge);
    }

    #[test]
    fn uhd_background_is_downsampled_to_the_retained_pixel_budget() {
        let mut jpeg = Vec::new();
        JpegEncoder::new(&mut jpeg)
            .encode(
                &vec![90; 3840 * 2160 * 3],
                3840,
                2160,
                ::image::ExtendedColorType::Rgb8,
            )
            .unwrap();
        let bitmap = Bitmap::decode(&jpeg).unwrap();
        let (width, height) = (bitmap.pixels.width(), bitmap.pixels.height());
        assert!(u64::from(width) * u64::from(height) <= MAX_PIXELS);
        assert!(width > 2000 && height > 1000);
        assert!((f64::from(width) / f64::from(height) - 16.0 / 9.0).abs() < 0.002);
        assert!(
            bitmap
                .pixels
                .data_as_u8_slice()
                .as_chunks::<4>()
                .0
                .iter()
                .all(|pixel| pixel[3] == 255 && (i16::from(pixel[0]) - 90).abs() < 3)
        );
    }

    const C: [f32; 2] = [0.5, 0.5];

    #[test]
    fn fit_centers_without_distorting_and_rejects_invalid_geometry() {
        let bounds = [10., 20., 100., 100.];
        assert_eq!(
            placement([200, 100], bounds, Fit::Contain, C).unwrap(),
            [10., 45., 100., 50.]
        );
        assert_eq!(
            placement([200, 100], bounds, Fit::Cover, C).unwrap(),
            [-40., 20., 200., 100.]
        );
        assert_eq!(placement([200, 100], bounds, Fit::Fill, C).unwrap(), bounds);
        assert_eq!(
            placement([100, 200], bounds, Fit::Cover, C).unwrap(),
            [10., -30., 100., 200.]
        );
        assert!(placement([0, 1], bounds, Fit::Cover, C).is_err());
        assert!(placement([1, 1], [0., 0., f32::NAN, 1.], Fit::Cover, C).is_err());
        assert!(placement([1, 1], [0., 0., -1., 1.], Fit::Cover, C).is_err());
        assert!(placement([1, u16::MAX], [0., 0., f32::MAX, 1.], Fit::Cover, C).is_err());
    }

    #[test]
    fn position_aligns_the_overflow_or_the_slack() {
        let bounds = [10., 20., 100., 100.];
        assert_eq!(
            placement([200, 100], bounds, Fit::Cover, [0., 0.]).unwrap(),
            [10., 20., 200., 100.]
        );
        assert_eq!(
            placement([200, 100], bounds, Fit::Cover, [1., 0.]).unwrap(),
            [-90., 20., 200., 100.]
        );
        assert_eq!(
            placement([200, 100], bounds, Fit::Contain, [0.5, 1.]).unwrap(),
            [10., 70., 100., 50.]
        );
        assert_eq!(
            placement([200, 100], bounds, Fit::Fill, [0., 1.]).unwrap(),
            bounds
        );
    }

    const SQUARE: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48"><rect width="48" height="48" fill="#f00"/></svg>"##;

    #[test]
    fn svg_rasterizes_to_the_box_including_upward() {
        let full = Bitmap::decode(SQUARE).unwrap();
        assert_eq!([full.pixels().width(), full.pixels().height()], [48, 48]);
        let big = Bitmap::decode_to(SQUARE, Bucket::of(181., 181.)).unwrap();
        assert!(big.pixels().width() >= 181);
        assert!(big.serves(Bucket::of(181., 181.)));
        assert!(!full.serves(Bucket::of(181., 181.)));
        // Premultiplied opaque red.
        assert_eq!(&big.pixels().data_as_u8_slice()[..4], &[255, 0, 0, 255]);
    }

    #[test]
    fn svg_is_recognised_after_a_prolog_and_never_loads_external_images() {
        let prolog = br#"<?xml version="1.0"?>
<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="8" height="8"><image width="8" height="8" xlink:href="/etc/hosts"/></svg>"#;
        let bitmap = Bitmap::decode(prolog).unwrap();
        assert!(bitmap.pixels().data_as_u8_slice().iter().all(|b| *b == 0));
        assert!(Bitmap::decode(b"<html></html>").is_err());
    }

    #[test]
    fn svg_decode_stays_within_the_pixel_budget() {
        let huge = br#"<svg xmlns="http://www.w3.org/2000/svg" width="100000" height="10"/>"#;
        let bitmap = Bitmap::decode_to(huge, Bucket::of(4096., 4096.)).unwrap();
        assert!(u32::from(bitmap.pixels().width()) <= MAX_DIMENSION);
        assert!(bitmap.byte_len() as u64 <= MAX_PIXELS * 4);
    }
}
