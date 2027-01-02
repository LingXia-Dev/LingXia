use async_trait::async_trait;
use serde::{Deserialize, Serialize};

/// Description of a top-level window belonging to the host app.
///
/// Returned by [`NativeScreenshot::list_app_windows`]. The `id` is opaque
/// platform-specific (macOS NSWindow.windowNumber, Windows HWND, etc.) and
/// is the value to pass back to [`NativeScreenshot::take_app_screenshot`] to
/// target that specific window.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WindowInfo {
    /// Opaque platform-specific identifier (stringified for portability).
    pub id: String,
    /// Window title (may be empty if the platform / app does not set one).
    pub title: String,
    /// `true` if this window currently has keyboard focus / is "key".
    pub focused: bool,
    /// `true` if this window is the app's main window (macOS concept).
    pub main: bool,
    /// `true` if the window is currently on-screen / not minimized.
    pub visible: bool,
    /// Width in the platform's window-content coordinate unit (points on
    /// Apple platforms, client pixels on Windows).
    pub width: u32,
    /// Height in the platform's window-content coordinate unit.
    pub height: u32,
}

/// The default-window policy capture and input share: `window_id` when given,
/// else the focused, then main, then any visible window.
pub fn pick_app_window(
    windows: Vec<WindowInfo>,
    window_id: Option<&str>,
) -> Result<WindowInfo, Error> {
    if let Some(window_id) = window_id {
        return windows
            .into_iter()
            .find(|window| window.id == window_id)
            .ok_or_else(|| {
                Error::invalid_arg(format!(
                    "window id does not belong to this app: {window_id}"
                ))
            });
    }
    windows
        .iter()
        .find(|window| window.focused && window.visible)
        .or_else(|| windows.iter().find(|window| window.main && window.visible))
        .or_else(|| windows.iter().find(|window| window.visible))
        .or_else(|| windows.first())
        .cloned()
        .ok_or_else(|| Error::internal("no app window is available".to_string()))
}

/// Quality preset for app screenshots (`lx.control.screenshot`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ScreenshotQuality {
    /// Fast, compact JPEG (q=60, longest edge capped at 1280 px).
    #[default]
    Low,
    /// Balanced full-resolution JPEG (q=82).
    Medium,
    /// Lossless full-resolution PNG.
    High,
}

impl ScreenshotQuality {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Low | Self::Medium => "jpg",
            Self::High => "png",
        }
    }
}

/// Encoded screenshot payload and dimensions.
#[derive(Debug, Clone)]
pub struct EncodedScreenshot {
    pub bytes: Vec<u8>,
    pub quality: ScreenshotQuality,
    pub width: u32,
    pub height: u32,
}

/// Capture a PNG snapshot of the host app's window(s).
///
/// Conceptually one level above `WebViewController::take_screenshot`: the
/// WebView API only sees web content, while this captures the entire window
/// the host renders — host-drawn navigation bars, native overlays, multiple
/// WebViews composited together, etc.
#[doc(hidden)]
#[async_trait]
pub trait NativeScreenshot: Send + Sync {
    /// Enumerate the app's top-level windows.
    ///
    /// Mobile platforms typically return a single "main" entry. Desktop
    /// platforms return one entry per open NSWindow / HWND.
    async fn list_app_windows(&self) -> Result<Vec<WindowInfo>, Error>;

    /// Resolve an optional id using the same default-window policy as capture
    /// and input ([`pick_app_window`] unless the platform knows better),
    /// returning the concrete target for automation metadata.
    async fn resolve_app_window(&self, window_id: Option<&str>) -> Result<WindowInfo, Error>;

    /// Capture and return PNG-encoded bytes of the app's window.
    ///
    /// When `window_id` is `None`, the platform picks a sensible default
    /// (key/focused window on desktop; the sole window on mobile).
    async fn take_app_screenshot(&self, window_id: Option<&str>) -> Result<Vec<u8>, Error>;

    /// Capture the app's window using a [`ScreenshotQuality`] preset.
    ///
    /// Platforms with raw pixel access (e.g. Android) override this to encode directly
    /// without a PNG intermediate; others transcode off the async executor via `spawn_blocking`.
    async fn take_app_screenshot_with_quality(
        &self,
        window_id: Option<&str>,
        quality: ScreenshotQuality,
    ) -> Result<EncodedScreenshot, Error> {
        let png = self.take_app_screenshot(window_id).await?;
        if quality == ScreenshotQuality::High {
            let (width, height) = png_dimensions(&png).ok_or_else(|| {
                Error::internal("app screenshot returned invalid PNG dimensions".to_string())
            })?;
            return Ok(EncodedScreenshot {
                bytes: png,
                quality,
                width,
                height,
            });
        }
        tokio::task::spawn_blocking(move || transcode_png_screenshot(png, quality))
            .await
            .map_err(|e| Error::internal(format!("app screenshot encode worker failed: {e}")))?
    }
}

use image::ImageEncoder as _;
use lingxia_error::Error;

/// Read width/height from a PNG IHDR chunk.
pub fn png_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
    if bytes.len() < 24 || &bytes[0..8] != PNG_SIGNATURE || &bytes[12..16] != b"IHDR" {
        return None;
    }
    let width = u32::from_be_bytes(bytes[16..20].try_into().ok()?);
    let height = u32::from_be_bytes(bytes[20..24].try_into().ok()?);
    (width > 0 && height > 0).then_some((width, height))
}

/// Encode an RGBA image according to `quality`.
pub fn encode_screenshot_image(
    image: image::RgbaImage,
    quality: ScreenshotQuality,
) -> Result<EncodedScreenshot, Error> {
    const LOW_MAX_EDGE: u32 = 1280;
    let image = if quality == ScreenshotQuality::Low {
        let max_edge = image.width().max(image.height());
        if max_edge > LOW_MAX_EDGE {
            let scale = (LOW_MAX_EDGE as f32) / (max_edge as f32);
            let target_w = ((image.width() as f32) * scale).round().max(1.0) as u32;
            let target_h = ((image.height() as f32) * scale).round().max(1.0) as u32;
            image::imageops::resize(
                &image,
                target_w,
                target_h,
                image::imageops::FilterType::Triangle,
            )
        } else {
            image
        }
    } else {
        image
    };
    let (width, height) = (image.width(), image.height());
    let bytes = match quality {
        ScreenshotQuality::High => encode_fast_png(&image)?,
        ScreenshotQuality::Low | ScreenshotQuality::Medium => {
            let jpeg_q = match quality {
                ScreenshotQuality::Low => 60,
                ScreenshotQuality::Medium => 82,
                ScreenshotQuality::High => unreachable!(),
            };
            let raw = image.as_raw();
            let mut rgb = Vec::with_capacity((width as usize) * (height as usize) * 3);
            for px in raw.as_chunks::<4>().0 {
                let a = px[3];
                if a == 255 {
                    rgb.extend_from_slice(&px[..3]);
                } else if a == 0 {
                    rgb.extend_from_slice(&[0, 0, 0]);
                } else {
                    let a = u16::from(a);
                    rgb.push(((u16::from(px[0]) * a + 127) / 255) as u8);
                    rgb.push(((u16::from(px[1]) * a + 127) / 255) as u8);
                    rgb.push(((u16::from(px[2]) * a + 127) / 255) as u8);
                }
            }
            let mut out = Vec::with_capacity((width as usize * height as usize) / 16);
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, jpeg_q)
                .write_image(&rgb, width, height, image::ExtendedColorType::Rgb8)
                .map_err(|e| Error::internal(format!("app screenshot jpeg encode: {e}")))?;
            out
        }
    };
    Ok(EncodedScreenshot {
        bytes,
        quality,
        width,
        height,
    })
}

/// Decode a PNG screenshot and re-encode according to `quality`.
pub fn transcode_png_screenshot(
    png: Vec<u8>,
    quality: ScreenshotQuality,
) -> Result<EncodedScreenshot, Error> {
    if quality == ScreenshotQuality::High {
        let (width, height) = png_dimensions(&png).ok_or_else(|| {
            Error::internal("app screenshot returned invalid PNG dimensions".to_string())
        })?;
        return Ok(EncodedScreenshot {
            bytes: png,
            quality,
            width,
            height,
        });
    }
    let image = image::load_from_memory_with_format(&png, image::ImageFormat::Png)
        .map_err(|e| Error::internal(format!("app screenshot decode: {e}")))?
        .into_rgba8();
    encode_screenshot_image(image, quality)
}

/// A GPU surface inside a window capture, in the capture's pixels. Window captures leave the
/// surface out (it is composited by the system), so its newest frame is drawn in beneath.
#[cfg(any(target_os = "android", target_env = "ohos", test))]
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct CapturedSurface {
    /// Names the surface to the installed [`SurfaceFrames`] source.
    pub handle: i64,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// The newest frame a GPU surface presented: width, height and straight-alpha RGBA rows;
/// `None` when it has none or is not on screen.
pub type SurfaceFrames = fn(handle: i64) -> Option<(u32, u32, Vec<u8>)>;

static SURFACE_FRAMES: std::sync::OnceLock<SurfaceFrames> = std::sync::OnceLock::new();

/// Installed by the host runtime, which owns the GPU presenters.
pub fn set_surface_frames(source: SurfaceFrames) {
    let _ = SURFACE_FRAMES.set(source);
}

/// `png` re-encoded with no row filters, so a test runtime without a JIT reads it with a
/// copy per row instead of a script loop per byte. Returns `png` unchanged if it does not decode.
#[cfg(any(target_os = "android", target_os = "windows"))]
pub fn unfiltered_png(png: Vec<u8>) -> Vec<u8> {
    use image::codecs::png::{CompressionType, FilterType, PngEncoder};
    let Ok(image) = image::load_from_memory_with_format(&png, image::ImageFormat::Png) else {
        return png;
    };
    let image = image.into_rgba8();
    let mut out = Vec::new();
    match PngEncoder::new_with_quality(&mut out, CompressionType::Fast, FilterType::NoFilter)
        .write_image(
            image.as_raw(),
            image.width(),
            image.height(),
            image::ExtendedColorType::Rgba8,
        ) {
        Ok(()) => out,
        Err(_) => png,
    }
}

/// Draw the surfaces beneath the PNG capture before encoding in the requested format.
#[cfg(any(target_os = "android", target_env = "ohos", test))]
pub(crate) fn composite_surfaces(
    capture: Vec<u8>,
    surfaces: &[CapturedSurface],
    quality: ScreenshotQuality,
) -> Result<EncodedScreenshot, Error> {
    let Some(source) = SURFACE_FRAMES.get() else {
        return transcode_png_screenshot(capture, quality);
    };
    let frames: Vec<_> = surfaces
        .iter()
        .filter(|surface| surface.width > 0 && surface.height > 0)
        .filter_map(|surface| source(surface.handle).map(|frame| (surface, frame)))
        .collect();
    if frames.is_empty() {
        return transcode_png_screenshot(capture, quality);
    }
    let window = image::load_from_memory_with_format(&capture, image::ImageFormat::Png)
        .map_err(|e| Error::internal(format!("app screenshot decode: {e}")))?
        .into_rgba8();
    encode_screenshot_image(composite_window_into_image(window, frames), quality)
}

/// Raw RGBA `window` (straight or premultiplied alpha) with each surface's newest frame
/// drawn beneath it, encoded once according to `quality`.
#[cfg(any(target_os = "android", test))]
pub(crate) fn composite_rgba_surfaces_with_quality(
    mut window: image::RgbaImage,
    surfaces: &[CapturedSurface],
    premultiplied: bool,
    quality: ScreenshotQuality,
) -> Result<EncodedScreenshot, Error> {
    if premultiplied {
        unpremultiply_rgba_in_place(window.as_mut());
    }
    let frames: Vec<_> = SURFACE_FRAMES
        .get()
        .map(|source| {
            surfaces
                .iter()
                .filter(|surface| surface.width > 0 && surface.height > 0)
                .filter_map(|surface| source(surface.handle).map(|frame| (surface, frame)))
                .collect()
        })
        .unwrap_or_default();
    if frames.is_empty() {
        return encode_screenshot_image(window, quality);
    }
    let composed = composite_window_into_image(window, frames);
    encode_screenshot_image(composed, quality)
}

/// Raw RGBA `window` (straight or premultiplied alpha) with each surface's newest frame
/// drawn beneath it, encoded once as a fast PNG.
#[cfg(test)]
pub(crate) fn composite_rgba_surfaces(
    window: image::RgbaImage,
    surfaces: &[CapturedSurface],
    premultiplied: bool,
) -> Result<Vec<u8>, Error> {
    Ok(composite_rgba_surfaces_with_quality(
        window,
        surfaces,
        premultiplied,
        ScreenshotQuality::High,
    )?
    .bytes)
}

#[cfg(any(target_os = "android", test))]
fn unpremultiply_rgba_in_place(rgba: &mut [u8]) {
    for pixel in rgba.as_chunks_mut::<4>().0 {
        let alpha = u16::from(pixel[3]);
        if alpha != 0 && alpha != 255 {
            for channel in &mut pixel[..3] {
                *channel = ((u16::from(*channel) * 255 + alpha / 2) / alpha).min(255) as u8;
            }
        }
    }
}

fn encode_fast_png(image: &image::RgbaImage) -> Result<Vec<u8>, Error> {
    use image::codecs::png::{CompressionType, FilterType, PngEncoder};
    let mut png = Vec::with_capacity((image.width() as usize * image.height() as usize) / 8);
    // `FilterType::Sub` turns solid UI runs into zeros so `CompressionType::Fast` (fdeflate)
    // stays fast while keeping PNG size ~150-300 KB instead of multi-MB.
    PngEncoder::new_with_quality(&mut png, CompressionType::Fast, FilterType::Sub)
        .write_image(
            image.as_raw(),
            image.width(),
            image.height(),
            image::ExtendedColorType::Rgba8,
        )
        .map_err(|e| Error::internal(format!("app screenshot encode: {e}")))?;
    Ok(png)
}

#[cfg(any(target_os = "android", target_env = "ohos", test))]
type CapturedFrame<'a> = (&'a CapturedSurface, (u32, u32, Vec<u8>));

#[cfg(any(target_os = "android", target_env = "ohos", test))]
fn surfaces_overlap(frames: &[CapturedFrame<'_>]) -> bool {
    for (i, (a, _)) in frames.iter().enumerate() {
        let ax1 = i64::from(a.x) + i64::from(a.width);
        let ay1 = i64::from(a.y) + i64::from(a.height);
        for (b, _) in &frames[i + 1..] {
            let bx1 = i64::from(b.x) + i64::from(b.width);
            let by1 = i64::from(b.y) + i64::from(b.height);
            if i64::from(a.x) < bx1
                && ax1 > i64::from(b.x)
                && i64::from(a.y) < by1
                && ay1 > i64::from(b.y)
            {
                return true;
            }
        }
    }
    false
}

/// Composites `frame` (straight RGBA) *under* `window` (straight RGBA) in-place at `(dst_x, dst_y)`.
#[cfg(any(target_os = "android", target_env = "ohos", test))]
fn composite_under_in_place(
    window: &mut image::RgbaImage,
    frame: &image::RgbaImage,
    dst_x: i32,
    dst_y: i32,
) {
    let win_w = window.width() as i64;
    let win_h = window.height() as i64;
    let frm_w = frame.width() as i64;
    let frm_h = frame.height() as i64;
    let dx = i64::from(dst_x);
    let dy = i64::from(dst_y);

    let x0 = dx.max(0);
    let y0 = dy.max(0);
    let x1 = (dx + frm_w).min(win_w);
    let y1 = (dy + frm_h).min(win_h);
    if x0 >= x1 || y0 >= y1 {
        return;
    }

    let win_stride = (window.width() as usize) * 4;
    let frm_stride = (frame.width() as usize) * 4;
    let win_raw = window.as_mut();
    let frm_raw = frame.as_raw();
    let src_x0 = (x0 - dx) as usize;
    let dst_x0 = x0 as usize;
    let span = (x1 - x0) as usize;

    for y in y0..y1 {
        let win_row = &mut win_raw[(y as usize) * win_stride + dst_x0 * 4..][..span * 4];
        let frm_row = &frm_raw[((y - dy) as usize) * frm_stride + src_x0 * 4..][..span * 4];
        for (top, bot) in win_row
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(frm_row.as_chunks::<4>().0)
        {
            let ta = top[3];
            if ta == 255 {
                continue;
            }
            if ta == 0 {
                top.copy_from_slice(bot);
                continue;
            }
            let ba = u32::from(bot[3]);
            if ba == 0 {
                continue;
            }
            let ta = u32::from(ta);
            let inv_ta = 255 - ta;
            let out_a_255 = ta * 255 + ba * inv_ta;
            let out_a = (out_a_255 + 127) / 255;
            if out_a == 0 {
                top.copy_from_slice(&[0, 0, 0, 0]);
            } else {
                let half = out_a_255 / 2;
                let top_w = ta * 255;
                let bot_w = ba * inv_ta;
                top[0] = ((u32::from(top[0]) * top_w + u32::from(bot[0]) * bot_w + half)
                    / out_a_255) as u8;
                top[1] = ((u32::from(top[1]) * top_w + u32::from(bot[1]) * bot_w + half)
                    / out_a_255) as u8;
                top[2] = ((u32::from(top[2]) * top_w + u32::from(bot[2]) * bot_w + half)
                    / out_a_255) as u8;
                top[3] = out_a as u8;
            }
        }
    }
}

#[cfg(any(target_os = "android", target_env = "ohos", test))]
fn composite_window_into_image(
    mut window: image::RgbaImage,
    frames: Vec<CapturedFrame<'_>>,
) -> image::RgbaImage {
    if !surfaces_overlap(&frames) {
        for (surface, (width, height, rgba)) in frames {
            let Some(frame) = image::RgbaImage::from_raw(width, height, rgba) else {
                continue;
            };
            let frame = if (width, height) == (surface.width, surface.height) {
                frame
            } else {
                image::imageops::resize(
                    &frame,
                    surface.width,
                    surface.height,
                    image::imageops::FilterType::Triangle,
                )
            };
            composite_under_in_place(&mut window, &frame, surface.x, surface.y);
        }
        return window;
    }

    let mut composed = image::RgbaImage::new(window.width(), window.height());
    for (surface, (width, height, rgba)) in frames {
        let Some(frame) = image::RgbaImage::from_raw(width, height, rgba) else {
            continue;
        };
        // A surface scaled by the system shows its frame at the size it was laid out.
        let frame = if (width, height) == (surface.width, surface.height) {
            frame
        } else {
            image::imageops::resize(
                &frame,
                surface.width,
                surface.height,
                image::imageops::FilterType::Triangle,
            )
        };
        image::imageops::replace(&mut composed, &frame, surface.x.into(), surface.y.into());
    }
    composite_under_in_place(&mut window, &composed, 0, 0);
    window
}

#[async_trait]
#[doc(hidden)]
pub trait NativeWindowRaise: Send + Sync {
    /// Bring one of the app's own windows (the same default as capture) in
    /// front of other apps' windows. `focus` also activates the app and makes
    /// the window key; without it keyboard focus stays where the user left it.
    ///
    /// The app acts on its own windows, so no Accessibility permission is
    /// involved. Returns the window as it is afterwards.
    async fn bring_app_window_to_front(
        &self,
        window_id: Option<&str>,
        focus: bool,
    ) -> Result<WindowInfo, Error>;

    /// Order the app's page window in front of other apps' windows only when it is minimized or
    /// nothing of it can be seen, without activating the app. Returns why it raised, or `None`.
    async fn raise_app_window_if_hidden(&self) -> Result<Option<&'static str>, Error>;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(image: &image::RgbaImage) -> Vec<u8> {
        let mut bytes = Vec::new();
        image::codecs::png::PngEncoder::new(&mut bytes)
            .write_image(
                image.as_raw(),
                image.width(),
                image.height(),
                image::ExtendedColorType::Rgba8,
            )
            .unwrap();
        bytes
    }

    #[test]
    fn a_surface_frame_shows_through_the_window_capture_and_under_its_chrome() {
        set_surface_frames(|handle| {
            (handle == 7).then(|| (2, 2, [[0u8, 0, 255, 255]; 4].concat()))
        });
        // A 4x4 window: an opaque red bar on the top row, a clear hole elsewhere.
        let mut window = image::RgbaImage::new(4, 4);
        for x in 0..4 {
            window.put_pixel(x, 0, image::Rgba([255, 0, 0, 255]));
        }
        let surfaces = [
            CapturedSurface {
                handle: 7,
                x: 0,
                y: 0,
                width: 4,
                height: 4,
            },
            CapturedSurface {
                handle: 8,
                x: 0,
                y: 0,
                width: 4,
                height: 4,
            },
        ];
        let out = composite_surfaces(png(&window), &surfaces, ScreenshotQuality::High).unwrap();
        let out = image::load_from_memory(&out.bytes).unwrap().into_rgba8();
        assert_eq!(
            out.get_pixel(1, 0).0,
            [255, 0, 0, 255],
            "chrome stays on top"
        );
        assert_eq!(
            out.get_pixel(2, 3).0,
            [0, 0, 255, 255],
            "the scaled frame fills the hole"
        );
        let low = composite_surfaces(png(&window), &surfaces, ScreenshotQuality::Low).unwrap();
        assert_eq!(&low.bytes[..2], &[0xff, 0xd8]);
        let pixel = image::load_from_memory(&low.bytes).unwrap().into_rgb8();
        assert!(
            pixel.get_pixel(2, 3)[2] > 150,
            "the JPEG includes the frame"
        );
        assert_eq!(
            composite_surfaces(png(&window), &surfaces[1..], ScreenshotQuality::High)
                .unwrap()
                .bytes,
            png(&window),
            "no frame leaves the capture as it was"
        );
    }

    #[test]
    fn premultiplied_rgba_window_composites_semi_transparent_chrome_over_surface() {
        set_surface_frames(|handle| {
            (handle == 7).then(|| (2, 2, [[0u8, 0, 255, 255]; 4].concat()))
        });
        // 4x4 premultiplied window: top row opaque red, second row 50% red (premul [128,0,0,128]), rest clear.
        let mut window = image::RgbaImage::new(4, 4);
        for x in 0..4 {
            window.put_pixel(x, 0, image::Rgba([255, 0, 0, 255]));
            window.put_pixel(x, 1, image::Rgba([128, 0, 0, 128]));
        }
        let surfaces = [CapturedSurface {
            handle: 7,
            x: 0,
            y: 0,
            width: 4,
            height: 4,
        }];
        let out = composite_rgba_surfaces(window, &surfaces, true).unwrap();
        let out = image::load_from_memory(&out).unwrap().into_rgba8();
        assert_eq!(out.get_pixel(1, 0).0, [255, 0, 0, 255], "opaque chrome");
        let blended = out.get_pixel(1, 1).0;
        assert!(
            (blended[0] as i32 - 128).abs() <= 2
                && blended[1] == 0
                && (blended[2] as i32 - 127).abs() <= 2
                && blended[3] == 255,
            "semi-transparent premultiplied chrome blends over blue surface: got {blended:?}"
        );
        assert_eq!(
            out.get_pixel(2, 3).0,
            [0, 0, 255, 255],
            "clear hole shows surface"
        );
    }

    #[test]
    fn screenshot_quality_presets_encode_expected_formats_and_sizes() {
        let img = image::RgbaImage::from_pixel(1080, 2160, image::Rgba([240, 244, 248, 255]));
        let low = encode_screenshot_image(img.clone(), ScreenshotQuality::Low).unwrap();
        assert_eq!(&low.bytes[..2], &[0xFF, 0xD8], "low is JPEG");
        assert_eq!(low.width, 640);
        assert_eq!(low.height, 1280);

        let med = encode_screenshot_image(img.clone(), ScreenshotQuality::Medium).unwrap();
        assert_eq!(&med.bytes[..2], &[0xFF, 0xD8], "medium is JPEG");
        assert_eq!(med.width, 1080);
        assert_eq!(med.height, 2160);

        let high = encode_screenshot_image(img, ScreenshotQuality::High).unwrap();
        assert_eq!(&high.bytes[..4], b"\x89PNG", "high is PNG");
        assert_eq!(high.width, 1080);
        assert_eq!(high.height, 2160);
    }
}
