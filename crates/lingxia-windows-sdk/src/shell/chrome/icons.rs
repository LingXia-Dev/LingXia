//! PNG icon cache for Windows shell chrome drawing.

use std::cell::Cell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, LazyLock, Mutex, MutexGuard, OnceLock};
use std::time::Duration;

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::{CreateBitmap, DeleteObject, HGDIOBJ};
use windows::Win32::UI::WindowsAndMessaging::{self, HICON, ICONINFO};
use windows::core::BOOL;

/// (path, size, template tint). A tint recolours an SVG glyph; raster icons
/// ignore it, so the same file may be cached once per tint.
type IconCacheKey = (PathBuf, u32, Option<u32>);
/// (mtime, len) of the source file when the handle was created. Favicon
/// cache files are rewritten in place on refresh, so a path-only key would
/// serve the old icon (or a memoized failure) forever.
type IconStamp = (u64, u64);
type IconHandleCache = HashMap<IconCacheKey, (IconStamp, Option<isize>)>;
type BytesIconCache = HashMap<(String, u32), (u64, Option<isize>)>;

static PANEL_ICON_HANDLES: OnceLock<Mutex<IconHandleCache>> = OnceLock::new();
static BYTES_ICON_HANDLES: OnceLock<Mutex<BytesIconCache>> = OnceLock::new();

/// (path, size) of an SVG icon.
type SvgIconKey = (PathBuf, u32);

/// An SVG icon in its own colours, drawn away from the paint that asks for it: a site or an
/// lxapp makes these files, and one can take long to draw.
struct SvgIcon {
    stamp: IconStamp,
    /// `None` until it is drawn.
    image: Option<Result<Arc<image::RgbaImage>, String>>,
    /// The windows that painted without it.
    waiting: Vec<Painter>,
}

/// What an icon file has to show.
pub(super) enum Icon {
    Ready(isize),
    /// An SVG not drawn yet: its place stays empty, and the window paints again once it is.
    Drawing,
    /// No file, or no picture in it.
    Missing,
}

impl From<Option<isize>> for Icon {
    fn from(handle: Option<isize>) -> Self {
        handle.map_or(Self::Missing, Self::Ready)
    }
}

/// A window that shows icons, and how it paints again. `window` is the host window that owns it,
/// whose thread runs `repaint`.
#[derive(Clone, Copy)]
struct Painter {
    window: isize,
    repaint: fn(HWND),
}

thread_local! {
    static PAINTING: Cell<Option<Painter>> = const { Cell::new(None) };
}

/// The window is painted until this drops.
#[must_use]
pub(crate) struct Painting(Option<Painter>);

impl Drop for Painting {
    fn drop(&mut self) {
        PAINTING.set(self.0);
    }
}

/// Every paint that draws icons from files holds one: an SVG icon it finds not ready calls
/// `repaint` with `host`, on that window's thread, once it is.
pub(crate) fn painting(host: HWND, repaint: fn(HWND)) -> Painting {
    Painting(PAINTING.replace(Some(Painter {
        window: host.0 as isize,
        repaint,
    })))
}

impl SvgIcon {
    fn wait(&mut self) {
        let Some(painter) = PAINTING.get() else {
            return;
        };
        let same = |other: &Painter| {
            other.window == painter.window && std::ptr::fn_addr_eq(other.repaint, painter.repaint)
        };
        if self.image.is_none() && !self.waiting.iter().any(same) {
            self.waiting.push(painter);
        }
    }
}

static SVG_ICONS: LazyLock<Mutex<HashMap<SvgIconKey, SvgIcon>>> = LazyLock::new(Default::default);
static SVG_DRAWN: Condvar = Condvar::new();
/// How long a menu about to open waits for an icon it is the first to ask for.
const MENU_PATIENCE: Duration = Duration::from_millis(100);

fn svg_icons() -> MutexGuard<'static, HashMap<SvgIconKey, SvgIcon>> {
    SVG_ICONS.lock().unwrap_or_else(|p| p.into_inner())
}

/// The SVG icon as far as it is drawn; `None` when this file was not asked for yet.
fn svg_icon(
    key: &SvgIconKey,
    stamp: IconStamp,
) -> Option<Option<Result<Arc<image::RgbaImage>, String>>> {
    svg_icons()
        .get_mut(key)
        .filter(|icon| icon.stamp == stamp)
        .map(|icon| {
            icon.wait();
            icon.image.clone()
        })
}

/// Waits for the SVG icon in `path` in every size it was asked for.
#[cfg(test)]
pub(super) fn wait_until_drawn(path: &Path) {
    let drawn = SVG_DRAWN.wait_timeout_while(svg_icons(), Duration::from_secs(20), |icons| {
        icons
            .iter()
            .any(|((of, _), icon)| of == path && icon.image.is_none())
    });
    assert!(!drawn.unwrap().1.timed_out(), "{}", path.display());
}

fn draw_svg_icon(key: SvgIconKey, stamp: IconStamp, svg: Vec<u8>) {
    {
        let mut icons = svg_icons();
        if icons.get(&key).is_some_and(|icon| icon.stamp == stamp) {
            return;
        }
        // Where the file changed while it was drawn, windows still wait for it.
        let waiting = icons
            .remove(&key)
            .map_or_else(Vec::new, |icon| icon.waiting);
        let icon = SvgIcon {
            stamp,
            image: None,
            waiting,
        };
        icons.insert(key.clone(), icon);
    }
    crate::svg_icon::spawn(move || {
        let image = rasterize_svg(&svg, key.1).map(Arc::new);
        // The file may have changed meanwhile and be drawn anew.
        let waiting = match svg_icons().get_mut(&key).filter(|icon| icon.stamp == stamp) {
            Some(icon) => {
                icon.image = Some(image);
                std::mem::take(&mut icon.waiting)
            }
            None => Vec::new(),
        };
        SVG_DRAWN.notify_all();
        for Painter { window, repaint } in waiting {
            crate::window_host::post_to_window_thread(
                window,
                Box::new(move || repaint(HWND(window as *mut c_void))),
            );
        }
    });
}

/// An icon from `path`; an SVG is a template whose glyph takes `tint`
/// (0xRRGGBB), as on macOS. Raster icons keep their own colours.
pub(super) fn cached_icon(path: &str, size: u32, tint: Option<u32>) -> Icon {
    let path = PathBuf::from(path);
    // A missing file (e.g. mid-replace during a favicon refresh) is never
    // memoized — the next repaint retries.
    let Some(stamp) = file_stamp(&path) else {
        return Icon::Missing;
    };
    let tint = tint.filter(|_| is_svg_path(&path));
    let key = (path.clone(), size, tint);
    let handles = PANEL_ICON_HANDLES.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut handles) = handles.lock() {
        if let Some((cached_stamp, handle)) = handles.get(&key)
            && *cached_stamp == stamp
        {
            return (*handle).into();
        }
        let handle = match create_icon_from_path(&path, size, tint, stamp) {
            Ok(Some(handle)) => Some(handle),
            Ok(None) => {
                if PAINTING.get().is_none() {
                    log::error!("nothing paints {} once it is drawn", path.display());
                }
                // The icon the file held before stays meanwhile.
                return match handles.get(&key) {
                    Some((_, Some(previous))) => Icon::Ready(*previous),
                    _ => Icon::Drawing,
                };
            }
            // A failure is memoized until the file changes, so it logs once.
            Err(err) => {
                log::warn!("{err}");
                None
            }
        };
        if let Some((_, Some(previous))) = handles.insert(key, (stamp, handle))
            && Some(previous) != handle
        {
            destroy_icon_handle(previous);
        }
        return handle.into();
    }
    match create_icon_from_path(&path, size, tint, stamp) {
        Ok(None) => Icon::Drawing,
        handle => handle.ok().flatten().into(),
    }
}

fn is_svg_path(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("svg"))
}

fn file_stamp(path: &Path) -> Option<IconStamp> {
    let meta = std::fs::metadata(path).ok()?;
    let modified = meta
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?;
    Some((modified.as_nanos() as u64, meta.len()))
}

pub(super) fn cached_png_bytes_icon_handle(
    cache_key: &str,
    png: &[u8],
    size: u32,
) -> Option<isize> {
    let hash = fnv1a64(png);
    let key = (cache_key.to_string(), size);
    let handles = BYTES_ICON_HANDLES.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut handles) = handles.lock() {
        if let Some((cached_hash, handle)) = handles.get(&key)
            && *cached_hash == hash
        {
            return *handle;
        }
        let handle = create_icon_from_png_bytes(png, size).ok();
        if let Some((_, Some(previous))) = handles.insert(key, (hash, handle))
            && Some(previous) != handle
        {
            destroy_icon_handle(previous);
        }
        return handle;
    }
    create_icon_from_png_bytes(png, size).ok()
}

/// The icon `path` holds; `None` while it is an SVG being drawn.
fn create_icon_from_path(
    path: &Path,
    size: u32,
    tint: Option<u32>,
    stamp: IconStamp,
) -> Result<Option<isize>, String> {
    let source = path.display().to_string();
    let key = (path.to_path_buf(), size);
    if let Some(image) = svg_icon(&key, stamp) {
        return create_icon_from_svg(image, size, tint, &source);
    }
    let data = std::fs::read(path)
        .map_err(|err| format!("Failed to read icon {}: {err}", path.display()))?;
    // The filename is not the container. A brand logo is often WebP bytes
    // behind a `.png` URL, and the lxapp caches that suffix. `image::open`
    // trusts the suffix, so the PNG decoder rejects the file and the slot
    // stays empty. macOS ImageIO sniffs, which is why the same file shows
    // there. Sniff here too; the suffix still decides an SVG template.
    if let Some(image) = decode_raster(&data) {
        // Raster tiles get an anti-aliased 22% corner in the bitmap. GDI
        // `CreateRoundRectRgn` clip aliases that arc into a staircase at 16px.
        return create_icon_from_image(image, size, &source, true).map(Some);
    }
    if is_svg_path(path) || looks_like_svg(&data) {
        draw_svg_icon(key.clone(), stamp, data);
        let image = svg_icon(&key, stamp).flatten();
        return create_icon_from_svg(image, size, tint, &source);
    }
    Err(format!(
        "Failed to load Windows shell icon {source}: unrecognized image"
    ))
}

fn create_icon_from_svg(
    image: Option<Result<Arc<image::RgbaImage>, String>>,
    size: u32,
    tint: Option<u32>,
    source: &str,
) -> Result<Option<isize>, String> {
    let Some(image) = image.transpose()? else {
        return Ok(None);
    };
    let mut image = (*image).clone();
    if let Some(tint) = tint {
        let [_, r, g, b] = tint.to_be_bytes();
        for pixel in image.pixels_mut() {
            pixel.0 = [r, g, b, pixel.0[3]];
        }
    }
    let image = image::DynamicImage::ImageRgba8(image);
    create_icon_from_image(image, size, source, false).map(Some)
}

/// Raster containers, identified from the bytes. `None` when this is not a
/// raster the shell can decode (an SVG, or something we do not support).
fn decode_raster(data: &[u8]) -> Option<image::DynamicImage> {
    image::ImageReader::new(std::io::Cursor::new(data))
        .with_guessed_format()
        .ok()
        .and_then(|reader| reader.decode().ok())
}

fn looks_like_svg(data: &[u8]) -> bool {
    let mut start = 0;
    if data.len() >= 3 && data[0] == 0xef && data[1] == 0xbb && data[2] == 0xbf {
        start = 3;
    }
    while start < data.len() && matches!(data[start], b' ' | b'\t' | b'\n' | b'\r') {
        start += 1;
    }
    let end = data.len().min(start.saturating_add(64));
    let head = data[start..end].to_ascii_lowercase();
    head.starts_with(b"<svg") || head.starts_with(b"<?xml") || head.starts_with(b"<!doctype")
}

/// An SVG file as premultiplied ARGB pixels in `tint`, for a menu item bitmap;
/// `None` too when it takes longer to draw than a menu waits.
pub(in crate::shell) fn svg_argb_premultiplied(
    path: &str,
    size: u32,
    tint: u32,
) -> Option<Vec<u32>> {
    let path = Path::new(path);
    let stamp = file_stamp(path)?;
    let key = (path.to_path_buf(), size);
    if svg_icon(&key, stamp).is_none() {
        draw_svg_icon(key.clone(), stamp, std::fs::read(path).ok()?);
        drop(
            SVG_DRAWN.wait_timeout_while(svg_icons(), MENU_PATIENCE, |icons| {
                icons.get(&key).is_some_and(|icon| icon.image.is_none())
            }),
        );
    }
    let image = svg_icon(&key, stamp)??
        .inspect_err(|err| log::warn!("{err}"))
        .ok()?;
    let [_, r, g, b] = tint.to_be_bytes();
    Some(
        image
            .pixels()
            .map(|pixel| {
                let a = u32::from(pixel.0[3]);
                let pm = |c: u8| u32::from(c) * a / 255;
                (a << 24) | (pm(r) << 16) | (pm(g) << 8) | pm(b)
            })
            .collect(),
    )
}

/// Rasterizes an SVG (icons may be SVG, as on macOS) to an `size`x`size`
/// straight-alpha RGBA image, fit to the square and centered.
fn rasterize_svg(svg: &[u8], size: u32) -> Result<image::RgbaImage, String> {
    let svg = std::str::from_utf8(svg).map_err(|err| format!("SVG icon is not UTF-8: {err}"))?;
    let tree =
        crate::svg_icon::parse(svg).map_err(|err| format!("Failed to parse SVG icon: {err}"))?;
    let svg_size = tree.size();
    let max_side = svg_size.width().max(svg_size.height());
    if max_side <= 0.0 {
        return Err("SVG icon has an empty viewport".to_string());
    }
    let scale = size as f32 / max_side;
    let offset_x = (size as f32 - svg_size.width() * scale) / 2.0;
    let offset_y = (size as f32 - svg_size.height() * scale) / 2.0;
    let transform = tiny_skia::Transform::from_row(scale, 0.0, 0.0, scale, offset_x, offset_y);
    let drawn = lingxia_view::svg::Picture::new(tree, transform, (size, size))
        .and_then(|picture| picture.draw())
        .map_err(|err| format!("Failed to draw SVG icon: {err}"))?;

    let mut image = image::RgbaImage::new(drawn.width(), drawn.height());
    for (pixel, out) in drawn.pixels().iter().zip(image.pixels_mut()) {
        let color = pixel.demultiply();
        *out = image::Rgba([color.red(), color.green(), color.blue(), color.alpha()]);
    }
    // One that takes too much to draw above 256 pixels came back smaller.
    if image.width() != size {
        image = image::imageops::resize(&image, size, size, image::imageops::FilterType::Triangle);
    }
    Ok(image)
}

fn create_icon_from_png_bytes(png: &[u8], size: u32) -> Result<isize, String> {
    let image = image::load_from_memory_with_format(png, image::ImageFormat::Png)
        .map_err(|err| format!("Failed to decode PNG icon bytes: {err}"))?;
    create_icon_from_image(image, size, "<png bytes>", false)
}

/// Same ratio as macOS `appTileCornerRatio` / the old GDI clip.
const APP_TILE_CORNER_RATIO: f32 = 0.22;

/// Soft-masks a square tile to a rounded rect. Coverage uses a 1px SDF so
/// the corner blends instead of a hard GDI region edge.
fn apply_app_tile_corners(image: &mut image::RgbaImage) {
    let width = image.width();
    let height = image.height();
    if width == 0 || height == 0 {
        return;
    }
    let half_w = width as f32 * 0.5;
    let half_h = height as f32 * 0.5;
    let radius = (width.min(height) as f32 * APP_TILE_CORNER_RATIO).max(1.0);
    for (x, y, pixel) in image.enumerate_pixels_mut() {
        let px = x as f32 + 0.5 - half_w;
        let py = y as f32 + 0.5 - half_h;
        let qx = px.abs() - half_w + radius;
        let qy = py.abs() - half_h + radius;
        let outside = qx.max(0.0).hypot(qy.max(0.0));
        let inside = qx.max(qy).min(0.0);
        let coverage = (0.5 - (outside + inside - radius)).clamp(0.0, 1.0);
        if coverage <= 0.0 {
            *pixel = image::Rgba([0, 0, 0, 0]);
            continue;
        }
        if coverage < 1.0 {
            pixel.0[3] = (f32::from(pixel.0[3]) * coverage).round() as u8;
        }
    }
}

fn create_icon_from_image(
    image: image::DynamicImage,
    size: u32,
    source: &str,
    tile_corners: bool,
) -> Result<isize, String> {
    // A non-square raster is centre-cropped to a square first, as macOS
    // does, instead of being squashed.
    let side = image.width().min(image.height());
    let image = if image.width() != image.height() {
        image.crop_imm(
            (image.width() - side) / 2,
            (image.height() - side) / 2,
            side,
            side,
        )
    } else {
        image
    };
    let mut image = image
        .resize_exact(size, size, image::imageops::FilterType::Lanczos3)
        .into_rgba8();
    if tile_corners {
        apply_app_tile_corners(&mut image);
    }

    let mut bgra = Vec::with_capacity(image.len());
    for pixel in image.pixels() {
        let [r, g, b, a] = pixel.0;
        bgra.extend_from_slice(&[b, g, r, a]);
    }

    unsafe {
        let width = size as i32;
        let height = size as i32;
        let color = CreateBitmap(width, height, 1, 32, Some(bgra.as_ptr().cast()));
        if color.is_invalid() {
            return Err(format!(
                "Failed to create Windows shell icon color bitmap from {source}"
            ));
        }

        let mask = CreateBitmap(width, height, 1, 1, None);
        if mask.is_invalid() {
            let _ = DeleteObject(HGDIOBJ(color.0));
            return Err(format!(
                "Failed to create Windows shell icon mask bitmap from {source}"
            ));
        }

        let info = ICONINFO {
            fIcon: BOOL(1),
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask,
            hbmColor: color,
        };
        let icon = WindowsAndMessaging::CreateIconIndirect(&info)
            .map_err(|err| format!("Failed to create Windows shell icon from {source}: {err}"))?;
        let _ = DeleteObject(HGDIOBJ(color.0));
        let _ = DeleteObject(HGDIOBJ(mask.0));
        Ok(icon.0 as isize)
    }
}

fn destroy_icon_handle(handle: isize) {
    if handle != 0 {
        unsafe {
            let _ = WindowsAndMessaging::DestroyIcon(HICON(handle as *mut c_void));
        }
    }
}

fn fnv1a64(bytes: &[u8]) -> u64 {
    const FNV_OFFSET: u64 = 0xcbf29ce484222325;
    const FNV_PRIME: u64 = 0x100000001b3;
    let mut hash = FNV_OFFSET;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Instant, SystemTime};

    #[test]
    fn webp_bytes_decode_even_when_a_url_named_them_png() {
        let pixel = image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
            2,
            2,
            image::Rgba([12, 34, 56, 255]),
        ));
        let mut webp = Vec::new();
        pixel
            .write_to(
                &mut std::io::Cursor::new(&mut webp),
                image::ImageFormat::WebP,
            )
            .expect("webp encoder");
        let decoded = decode_raster(&webp).expect("sniffed webp").to_rgba8();
        assert_eq!(decoded.dimensions(), (2, 2));
        assert_eq!(decoded.get_pixel(0, 0).0, [12, 34, 56, 255]);

        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"></svg>"#;
        assert!(decode_raster(svg).is_none());
        assert!(looks_like_svg(svg));
    }

    #[test]
    fn an_svg_icon_too_tall_to_draw_is_refused() {
        let tall = br#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><path d="M0-6e8H8V8L0 9z"/></svg>"#;
        assert!(rasterize_svg(tall, 8).is_err());
    }

    #[test]
    fn an_svg_icon_draws_the_picture_it_embeds_and_never_a_file_it_links_to() {
        let dir = std::env::temp_dir().join(format!("lingxia-icons-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let file = dir.join("private.png");
        image::RgbaImage::from_pixel(8, 8, image::Rgba([255, 0, 0, 255]))
            .save(&file)
            .expect("write picture");
        let icon = |href: &str| {
            format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><image href="{href}" width="8" height="8"/></svg>"#
            )
        };
        let embed = |mime: &str, bytes: &[u8]| {
            let bytes: String = bytes.iter().map(|byte| format!("%{byte:02X}")).collect();
            format!("data:{mime},{bytes}")
        };
        let drawn = |href: &str| {
            let image = rasterize_svg(icon(href).as_bytes(), 8).expect("rasterize");
            image.pixels().filter(|pixel| pixel.0[3] != 0).count()
        };
        let path = file.to_str().unwrap();
        let picture = std::fs::read(&file).expect("read picture");
        assert_eq!(drawn(path), 0, "a linked file");
        assert_eq!(drawn(&embed("image/png", &picture)), 64, "embedded");
        let mislabelled = embed("image/svg+xml", &picture);
        assert_eq!(drawn(&mislabelled), 64, "embedded as something else");
        let embedded = icon(&embed("image/png", &picture));
        let nested = embed("image/svg+xml", embedded.as_bytes());
        assert_eq!(drawn(&nested), 0, "an embedded SVG");
        let mut huge = std::io::Cursor::new(Vec::new());
        image::GrayImage::new(4096, 4097)
            .write_to(&mut huge, image::ImageFormat::Png)
            .expect("encode picture");
        let huge = embed("image/png", huge.get_ref());
        assert_eq!(drawn(&huge), 0, "more pixels than an icon needs");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// What a window that keeps painting `path` ends up drawing.
    fn painted(path: &Path) -> Option<isize> {
        let asked = Instant::now();
        while asked.elapsed() < Duration::from_secs(20) {
            if let Icon::Ready(handle) = cached_icon(path.to_str().unwrap(), 16, None) {
                return Some(handle);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        None
    }

    #[test]
    fn a_paint_waits_for_no_svg_icon_and_one_that_never_ends_holds_up_no_other() {
        let dir = std::env::temp_dir().join(format!("lingxia-slow-icons-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let file = |name: &str, svg: &str| {
            let path = dir.join(name);
            std::fs::write(&path, svg).expect("write icon");
            path
        };
        let square = r#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><rect width="8" height="8"/></svg>"#;
        let first = file(
            "first.svg",
            &format!("{square}{}", crate::svg_icon::HOLDABLE),
        );
        let drawing = |path: &Path| {
            let icon = cached_icon(path.to_str().unwrap(), 16, None);
            matches!(icon, Icon::Drawing)
        };
        let held = crate::svg_icon::hold();
        assert!(drawing(&first), "the paint waited");
        drop(held);
        assert!(painted(&first).is_some());

        let endless = file("endless.svg", crate::svg_icon::ENDLESS);
        assert!(drawing(&endless));
        assert!(painted(&file("second.svg", square)).is_some());
        assert!(drawing(&endless));
        assert_eq!(
            svg_argb_premultiplied(endless.to_str().unwrap(), 16, 0),
            None,
            "a menu"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_broken_svg_icon_is_tried_again_only_when_its_file_changes() {
        let path = std::env::temp_dir().join(format!("lingxia-icon-{}.svg", std::process::id()));
        let good = r#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><rect width="8" height="8"/></svg>"#.to_owned() + crate::svg_icon::HOLDABLE;
        let write = |svg: &str, modified: SystemTime| {
            std::fs::write(&path, svg).expect("write icon");
            let file = std::fs::File::options().write(true).open(&path);
            file.and_then(|file| file.set_modified(modified))
                .expect("set time");
        };
        let settled = || {
            let icon = svg_icon(&(path.clone(), 16), file_stamp(&path).unwrap());
            icon.flatten().map(|image| image.is_ok())
        };
        let then = SystemTime::now() - Duration::from_secs(60);
        write(&good.replace("</svg>", "</sv >"), then);
        let icon = || cached_icon(path.to_str().unwrap(), 16, None);
        let held = crate::svg_icon::hold();
        assert!(matches!(icon(), Icon::Drawing));
        drop(held);
        let asked = Instant::now();
        while settled().is_none() && asked.elapsed() < Duration::from_secs(20) {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(settled(), Some(false));

        write(&good, then);
        assert!(matches!(icon(), Icon::Missing));
        assert_eq!(settled(), Some(false), "tried again");
        write(&good, then + Duration::from_secs(30));
        assert!(painted(&path).is_some());
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn app_tile_corners_are_transparent_and_center_stays_opaque() {
        let mut image = image::RgbaImage::from_pixel(16, 16, image::Rgba([20, 40, 80, 255]));
        apply_app_tile_corners(&mut image);
        assert_eq!(image.get_pixel(0, 0).0[3], 0);
        assert_eq!(image.get_pixel(15, 0).0[3], 0);
        assert_eq!(image.get_pixel(0, 15).0[3], 0);
        assert_eq!(image.get_pixel(15, 15).0[3], 0);
        assert_eq!(image.get_pixel(8, 8).0[3], 255);
        let fringe = image.get_pixel(1, 0).0[3];
        assert!(
            fringe > 0 && fringe < 255,
            "corner fringe should be anti-aliased, got {fringe}"
        );
    }
}
