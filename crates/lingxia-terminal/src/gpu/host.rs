//! Handle-based FFI host registry for `lingxia_terminal::gpu`.
//!
//! Allows non-Rust hosts (macOS Swift via `swift_bridge`) to bind a `CAMetalLayer`
//! (or run headless for offscreen screenshot capture), sharing the exact `wgpu` +
//! WGSL instanced quad pipeline, glyph atlas, and procedural sprites with Windows.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};

use super::atlas::{AtlasSprite, SPRITE_STYLE, sprite_atlas_key};
use super::pipeline::{GpuContext, GpuSurface, TerminalPipeline};
use super::scene::{DrawBatch, Quad, TextureId};
use super::{RasterizedGlyph, sprites};

/// Fixed 24-byte batch record passed across FFI alongside `Quad` instances.
/// `texture_id == 0` selects the glyph atlas; non-zero selects an uploaded texture.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FfiDrawBatch {
    pub start: u32,
    pub end: u32,
    pub texture_id: u64,
    pub linear: u32,
    pub _pad: u32,
}

/// Glyph/sprite lookup result returned across FFI.
/// `status`: `0` = cache miss, `1` = hit (UV & metrics valid), `2` = cached empty glyph.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct FfiSpriteInfo {
    pub status: u8,
    pub colored: bool,
    pub u0: f32,
    pub v0: f32,
    pub u1: f32,
    pub v1: f32,
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
}

impl FfiSpriteInfo {
    fn hit(sprite: AtlasSprite) -> Self {
        Self {
            status: 1,
            colored: sprite.colored,
            u0: sprite.uv[0],
            v0: sprite.uv[1],
            u1: sprite.uv[2],
            v1: sprite.uv[3],
            left: sprite.left,
            top: sprite.top,
            width: sprite.width,
            height: sprite.height,
        }
    }

    fn empty() -> Self {
        Self {
            status: 2,
            ..Default::default()
        }
    }
}

/// Pointer into the host's retained offscreen BGRA8 capture buffer.
/// Valid until the next capture call on the same handle or handle destruction.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FfiCaptureView {
    pub ok: bool,
    pub ptr: usize,
    pub len: usize,
    pub width: u32,
    pub height: u32,
}

/// Base slot offset for FFI font hashes so they never collide with `0..4` or `SPRITE_STYLE`.
const FFI_FONT_SLOT_BASE: usize = 16;

struct HostSurface {
    surface: Option<GpuSurface>,
    pipeline: TerminalPipeline,
    font_slots: HashMap<u64, usize>,
    next_font_slot: usize,
    last_capture: Vec<u8>,
}

impl HostSurface {
    fn slot_for(&mut self, font_hash: u64) -> usize {
        if let Some(&slot) = self.font_slots.get(&font_hash) {
            return slot;
        }
        let slot = self.next_font_slot;
        self.next_font_slot += 1;
        self.font_slots.insert(font_hash, slot);
        slot
    }
}

static NEXT_HANDLE: AtomicU64 = AtomicU64::new(1);
static HOSTS: LazyLock<Mutex<HashMap<u64, HostSurface>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn with_host<R>(handle: u64, default: R, f: impl FnOnce(&mut HostSurface) -> R) -> R {
    if handle == 0 {
        return default;
    }
    let mut map = HOSTS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    match map.get_mut(&handle) {
        Some(host) => f(host),
        None => default,
    }
}

/// Create a headless GPU pipeline handle (for offscreen screenshot capture before
/// a window layer is bound). Returns `0` on failure.
pub fn create_headless() -> u64 {
    let pipeline = match TerminalPipeline::new_headless(&GpuContext::shared()) {
        Ok(pipeline) => pipeline,
        Err(error) => {
            log::error!("terminal GPU headless pipeline creation failed: {error}");
            return 0;
        }
    };
    let handle = NEXT_HANDLE.fetch_add(1, Ordering::Relaxed);
    let mut map = HOSTS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    map.insert(
        handle,
        HostSurface {
            surface: None,
            pipeline,
            font_slots: HashMap::new(),
            next_font_slot: FFI_FONT_SLOT_BASE,
            last_capture: Vec::new(),
        },
    );
    handle
}

/// Bind a macOS `CAMetalLayer` pointer to the shared `wgpu` renderer. Returns `0` on failure.
///
/// # Safety
/// `layer_ptr` must be a valid `CAMetalLayer` pointer that stays alive until [`destroy`].
#[cfg(target_vendor = "apple")]
pub unsafe fn create_metal(layer_ptr: usize, width: u32, height: u32) -> u64 {
    let Some(layer) = std::ptr::NonNull::new(layer_ptr as *mut std::ffi::c_void) else {
        return 0;
    };
    let surface = match unsafe {
        GpuSurface::from_metal_layer(&GpuContext::shared(), layer, width.max(1), height.max(1))
    } {
        Ok(surface) => surface,
        Err(error) => {
            log::error!("terminal GPU Metal surface creation failed: {error}");
            return 0;
        }
    };
    let pipeline = TerminalPipeline::new(&surface, wgpu::Device::create_texture);
    let handle = NEXT_HANDLE.fetch_add(1, Ordering::Relaxed);
    let mut map = HOSTS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    map.insert(
        handle,
        HostSurface {
            surface: Some(surface),
            pipeline,
            font_slots: HashMap::new(),
            next_font_slot: FFI_FONT_SLOT_BASE,
            last_capture: Vec::new(),
        },
    );
    handle
}

pub fn destroy(handle: u64) {
    if handle == 0 {
        return;
    }
    let mut map = HOSTS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    map.remove(&handle);
}

pub fn resize(handle: u64, width: u32, height: u32) -> bool {
    with_host(handle, false, |host| {
        let Some(surface) = host.surface.as_mut() else {
            return false;
        };
        surface.resize(width.max(1), height.max(1)).is_ok()
    })
}

/// Reclaims a full atlas at a clean frame boundary. Returns `true` if the atlas
/// was reset (meaning any host-side glyph cache must also clear).
pub fn prepare_frame(handle: u64) -> bool {
    with_host(handle, false, |host| {
        if host.pipeline.prepare_frame() {
            host.font_slots.clear();
            host.next_font_slot = FFI_FONT_SLOT_BASE;
            true
        } else {
            false
        }
    })
}

pub fn reset_atlas(handle: u64) {
    with_host(handle, (), |host| {
        host.pipeline.reset_glyphs();
        host.font_slots.clear();
        host.next_font_slot = FFI_FONT_SLOT_BASE;
    });
}

pub fn solid_uv(handle: u64) -> FfiSpriteInfo {
    with_host(handle, FfiSpriteInfo::default(), |host| {
        let uv = host.pipeline.solid_uv();
        FfiSpriteInfo {
            status: 1,
            colored: false,
            u0: uv[0],
            v0: uv[1],
            u1: uv[2],
            v1: uv[3],
            left: 0.0,
            top: 0.0,
            width: 1.0,
            height: 1.0,
        }
    })
}

pub fn lookup_glyph(handle: u64, font_hash: u64, glyph: u16) -> FfiSpriteInfo {
    with_host(handle, FfiSpriteInfo::default(), |host| {
        let Some(&slot) = host.font_slots.get(&font_hash) else {
            return FfiSpriteInfo::default();
        };
        match host.pipeline.atlas().sprite(u32::from(glyph), slot) {
            None => FfiSpriteInfo::default(),
            Some(None) => FfiSpriteInfo::empty(),
            Some(Some(sprite)) => FfiSpriteInfo::hit(sprite),
        }
    })
}

#[allow(clippy::too_many_arguments)]
pub fn insert_glyph(
    handle: u64,
    font_hash: u64,
    glyph: u16,
    width: u32,
    height: u32,
    left: i32,
    top: i32,
    colored: bool,
    pixels: &[u8],
) -> FfiSpriteInfo {
    with_host(handle, FfiSpriteInfo::default(), |host| {
        let slot = host.slot_for(font_hash);
        let key = u32::from(glyph);
        if width == 0 || height == 0 || pixels.len() < (width as usize * height as usize * 4) {
            host.pipeline.atlas_mut().insert_sprite(key, slot, None);
            return FfiSpriteInfo::empty();
        }
        let raster = RasterizedGlyph {
            width,
            height,
            left,
            top,
            colored,
            pixels: pixels[..(width as usize * height as usize * 4)].to_vec(),
        };
        match host
            .pipeline
            .atlas_mut()
            .insert_sprite(key, slot, Some(&raster))
        {
            Some(sprite) => FfiSpriteInfo::hit(sprite),
            // `None` on a valid bitmap means atlas overflowed: return status 0 (miss)
            // rather than status 2 (permanent empty) so the next frame re-inserts it!
            None => FfiSpriteInfo::default(),
        }
    })
}

pub fn sprite_handles(scalar: u32) -> bool {
    sprites::handles(scalar)
}

pub fn get_or_draw_sprite(
    handle: u64,
    scalar: u32,
    columns: u8,
    cell_width: f32,
    line_height: f32,
    baseline: f32,
) -> FfiSpriteInfo {
    with_host(handle, FfiSpriteInfo::default(), |host| {
        let key = sprite_atlas_key(scalar, columns);
        if let Some(cached) = host.pipeline.atlas().sprite(key, SPRITE_STYLE) {
            return match cached {
                Some(sprite) => FfiSpriteInfo::hit(sprite),
                None => FfiSpriteInfo::empty(),
            };
        }
        let drawn = sprites::draw(scalar, columns, cell_width, line_height, baseline);
        match host
            .pipeline
            .atlas_mut()
            .insert_sprite(key, SPRITE_STYLE, drawn.as_ref())
        {
            Some(sprite) => FfiSpriteInfo::hit(sprite),
            None => FfiSpriteInfo::default(),
        }
    })
}

pub fn upload_texture(handle: u64, width: u32, height: u32, pixels: &[u8], srgb: bool) -> u64 {
    with_host(handle, 0, |host| {
        if width == 0 || height == 0 || pixels.len() < (width as usize * height as usize * 4) {
            return 0;
        }
        host.pipeline
            .upload_bgra_texture(
                width,
                height,
                &pixels[..(width as usize * height as usize * 4)],
                srgb,
            )
            .0
    })
}

pub fn remove_texture(handle: u64, texture_id: u64) {
    if texture_id == 0 {
        return;
    }
    with_host(handle, (), |host| {
        host.pipeline.remove_texture(TextureId(texture_id));
    });
}

/// Present a frame built by the host using `Quad` and `FfiDrawBatch` slices.
///
/// # Safety
/// `quads_ptr` / `batches_ptr` must be valid for `quads_len` / `batches_len` elements when non-zero.
pub unsafe fn present(
    handle: u64,
    clear_rgb: u32,
    quads_ptr: usize,
    quads_len: usize,
    batches_ptr: usize,
    batches_len: usize,
) -> bool {
    let (quads, batches) =
        unsafe { decode_draw_lists(quads_ptr, quads_len, batches_ptr, batches_len) };
    with_host(handle, false, |host| {
        let Some(surface) = host.surface.as_mut() else {
            return false;
        };
        if let Err(error) = surface.present(&mut host.pipeline, clear_rgb, quads, &batches) {
            log::warn!("terminal GPU present failed: {error}");
            return false;
        }
        true
    })
}

/// Render offscreen into a BGRA8 buffer of `(width, height)` for screenshot
/// automation without resizing or touching any bound window surface.
///
/// # Safety
/// `quads_ptr` / `batches_ptr` must be valid for `quads_len` / `batches_len` elements when non-zero.
#[allow(clippy::too_many_arguments)]
pub unsafe fn capture_bgra(
    handle: u64,
    width: u32,
    height: u32,
    clear_rgb: u32,
    quads_ptr: usize,
    quads_len: usize,
    batches_ptr: usize,
    batches_len: usize,
) -> FfiCaptureView {
    if width == 0 || height == 0 {
        return FfiCaptureView::default();
    }
    let (quads, batches) =
        unsafe { decode_draw_lists(quads_ptr, quads_len, batches_ptr, batches_len) };
    with_host(handle, FfiCaptureView::default(), |host| {
        match host
            .pipeline
            .render_offscreen_bgra(width, height, clear_rgb, quads, &batches)
        {
            Ok(pixels) => {
                host.last_capture = pixels;
                FfiCaptureView {
                    ok: true,
                    ptr: host.last_capture.as_ptr() as usize,
                    len: host.last_capture.len(),
                    width,
                    height,
                }
            }
            Err(error) => {
                log::warn!("terminal GPU capture failed: {error}");
                FfiCaptureView::default()
            }
        }
    })
}

unsafe fn decode_draw_lists<'a>(
    quads_ptr: usize,
    quads_len: usize,
    batches_ptr: usize,
    batches_len: usize,
) -> (&'a [Quad], Vec<DrawBatch>) {
    let quads = if quads_ptr != 0 && quads_len > 0 {
        unsafe { std::slice::from_raw_parts(quads_ptr as *const Quad, quads_len) }
    } else {
        &[]
    };
    let ffi_batches = if batches_ptr != 0 && batches_len > 0 {
        unsafe { std::slice::from_raw_parts(batches_ptr as *const FfiDrawBatch, batches_len) }
    } else {
        &[]
    };
    let batches = ffi_batches
        .iter()
        .map(|batch| DrawBatch {
            range: (batch.start as usize)..(batch.end as usize),
            texture: (batch.texture_id != 0).then_some(TextureId(batch.texture_id)),
            linear: batch.linear != 0,
        })
        .collect();
    (quads, batches)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ffi_abi_strides_are_locked() {
        assert_eq!(std::mem::size_of::<Quad>(), 64);
        assert_eq!(std::mem::size_of::<FfiDrawBatch>(), 24);
    }

    #[test]
    fn sentinel_handle_zero_is_safe_noop() {
        assert!(!resize(0, 100, 100));
        assert!(!prepare_frame(0));
        assert_eq!(solid_uv(0).status, 0);
        assert_eq!(lookup_glyph(0, 1, 2).status, 0);
        assert_eq!(upload_texture(0, 1, 1, &[0; 4], false), 0);
        assert!(sprite_handles(0x2500));
        assert!(!sprite_handles('A' as u32));
        destroy(0);
    }

    #[test]
    fn headless_host_captures_offscreen_without_window_surface() {
        let handle = create_headless();
        if handle == 0 {
            return;
        }
        let sprite = get_or_draw_sprite(handle, 0x2588, 2, 8.0, 16.0, 12.0);
        assert_eq!(sprite.status, 1);
        assert_eq!(sprite.width, 16.0);
        let view = unsafe { capture_bgra(handle, 32, 16, 0x112233, 0, 0, 0, 0) };
        assert!(view.ok);
        assert_eq!(view.len, 32 * 16 * 4);
        destroy(handle);
    }
}
