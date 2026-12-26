//! Vulkan canvas slots: an `AHardwareBuffer` (Android) or `OH_NativeBuffer` (HarmonyOS) that the
//! page device and the UI device both import, the video path's import. A canvas format the
//! platform has no buffer for (BGRA on Android) gets an RGBA8 slot: the page draws into a texture
//! of its own format, copied into the slot by a draw at each frame's end.
use super::{RingError, RingMemory, SlotDesc, copy_frame};
use crate::renderer::video::external::{External, import, vk_format};
use std::ffi::c_void;

pub struct VulkanMemory;

/// One platform buffer reference and the format it holds; dropping it releases that reference
/// only, and each import holds its own.
pub struct Buffer(*mut c_void, wgpu::TextureFormat);

// SAFETY: a platform buffer reference may be released from any thread.
unsafe impl Send for Buffer {}
unsafe impl Sync for Buffer {}

impl Drop for Buffer {
    fn drop(&mut self) {
        // SAFETY: `self.0` is a reference this slot took at allocation.
        unsafe { platform::release(self.0) };
    }
}

const LABEL: &str = "LingXia canvas slot";

impl RingMemory for VulkanMemory {
    type Slot = Buffer;
    /// The slot's own texture when the page draws into one of another format.
    type PageBinding = Option<wgpu::Texture>;

    fn alloc(&self, _device: &wgpu::Device, desc: &SlotDesc) -> Result<Buffer, RingError> {
        let format = if platform::format(desc.format).is_some() {
            desc.format
        } else {
            wgpu::TextureFormat::Rgba8Unorm
        };
        if vk_format(format).is_none() {
            return Err(RingError::NoImport(format!("{format:?} slots")));
        }
        let code = platform::format(format)
            .ok_or_else(|| RingError::NoImport(format!("no {format:?} platform buffer")))?;
        // SAFETY: a plain allocation; the reference is the slot's.
        let buffer = unsafe { platform::alloc(desc.size, code) }.map_err(RingError::Failed)?;
        Ok(Buffer(buffer, format))
    }

    fn wrap_page(
        &self,
        slot: &Buffer,
        device: &wgpu::Device,
        desc: &SlotDesc,
    ) -> Result<(wgpu::Texture, Option<wgpu::Texture>), RingError> {
        // The page renders into it (and the opaque alpha pass does), and `end_frame` hands it to
        // the UI device in the sampled layout.
        let usage = desc.usage
            | wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::TEXTURE_BINDING;
        let converted = slot.1 != desc.format;
        let external = External {
            size: desc.size,
            format: slot.1,
            usage: if converted {
                wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING
            } else {
                usage
            },
            view_formats: if converted { &[] } else { &desc.view_formats },
            label: LABEL,
            // Marked initialized: wgpu cannot lazily clear imported memory; the ring clears each
            // frame's slot itself (a copied slot is wholly written by each copy).
            uses: wgpu::TextureUses::UNINITIALIZED,
        };
        // SAFETY: the buffer is the slot's, of `desc.size` and `slot.1`, render and texture usage.
        let texture = unsafe { import(device, slot.0, &external) }.map_err(RingError::Failed)?;
        if !converted {
            return Ok((texture, None));
        }
        let page = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(LABEL),
            size: wgpu::Extent3d {
                width: desc.size[0],
                height: desc.size[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: desc.format,
            usage,
            view_formats: &desc.view_formats,
            texture_binding_view_dimension: None,
        });
        Ok((page, Some(texture)))
    }

    fn foreign(&self, binding: &Option<wgpu::Texture>) -> bool {
        binding.is_none()
    }

    fn wrap_ui(
        &self,
        slot: &Buffer,
        device: &wgpu::Device,
        desc: &SlotDesc,
    ) -> Result<wgpu::Texture, RingError> {
        let external = External {
            size: desc.size,
            format: slot.1,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            label: LABEL,
            // The page leaves each frame in the sampled layout (`end_frame`).
            uses: wgpu::TextureUses::RESOURCE,
        };
        // SAFETY: as in `wrap_page`.
        unsafe { import(device, slot.0, &external) }.map_err(RingError::Failed)
    }

    fn end_frame(
        &self,
        _slot: &Buffer,
        binding: &Option<wgpu::Texture>,
        page: &wgpu::Texture,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> Result<(), RingError> {
        let mut encoder = device.create_command_encoder(&Default::default());
        let slot = match binding {
            Some(slot) => {
                copy_frame(device, &mut encoder, page, slot);
                slot
            }
            None => page,
        };
        // The two devices track layouts apart: the page leaves the frame in the layout the UI
        // device's import assumes.
        encoder.transition_resources(
            std::iter::empty(),
            std::iter::once(wgpu::TextureTransition {
                texture: slot,
                selector: None,
                state: wgpu::TextureUses::RESOURCE,
            }),
        );
        queue.submit([encoder.finish()]);
        Ok(())
    }

    fn release_page(
        &self,
        _slot: &Buffer,
        _device: &wgpu::Device,
        _binding: Option<wgpu::Texture>,
    ) {
    }
}

#[cfg(target_os = "android")]
mod platform {
    use std::ffi::c_void;

    const USAGE: u64 = (1 << 8) | (1 << 9); // GPU_SAMPLED_IMAGE | GPU_COLOR_OUTPUT

    #[repr(C)]
    struct Desc {
        width: u32,
        height: u32,
        layers: u32,
        format: u32,
        usage: u64,
        stride: u32,
        rfu0: u32,
        rfu1: u64,
    }

    #[link(name = "android")]
    unsafe extern "C" {
        fn AHardwareBuffer_allocate(desc: *const Desc, out: *mut *mut c_void) -> i32;
        fn AHardwareBuffer_release(buffer: *mut c_void);
    }

    pub(super) fn format(format: wgpu::TextureFormat) -> Option<u32> {
        match format {
            wgpu::TextureFormat::Rgba8Unorm => Some(1),
            wgpu::TextureFormat::Rgba16Float => Some(0x16),
            _ => None,
        }
    }

    pub(super) unsafe fn alloc(size: [u32; 2], format: u32) -> Result<*mut c_void, String> {
        let desc = Desc {
            width: size[0],
            height: size[1],
            layers: 1,
            format,
            usage: USAGE,
            stride: 0,
            rfu0: 0,
            rfu1: 0,
        };
        let mut buffer = std::ptr::null_mut();
        if unsafe { AHardwareBuffer_allocate(&desc, &mut buffer) } != 0 || buffer.is_null() {
            return Err(format!(
                "AHardwareBuffer_allocate failed for a {}x{} canvas slot",
                size[0], size[1]
            ));
        }
        Ok(buffer)
    }

    pub(super) unsafe fn release(buffer: *mut c_void) {
        unsafe { AHardwareBuffer_release(buffer) };
    }
}

#[cfg(target_env = "ohos")]
mod platform {
    use std::ffi::c_void;

    const USAGE: i32 = (1 << 8) | (1 << 9); // NATIVEBUFFER_USAGE_HW_RENDER | HW_TEXTURE

    /// `OH_NativeBuffer_Config`.
    #[repr(C)]
    struct Config {
        width: i32,
        height: i32,
        format: i32,
        usage: i32,
        stride: i32,
    }

    #[link(name = "native_buffer")]
    unsafe extern "C" {
        fn OH_NativeBuffer_Alloc(config: *const Config) -> *mut c_void;
        fn OH_NativeBuffer_Unreference(buffer: *mut c_void) -> i32;
    }

    pub(super) fn format(format: wgpu::TextureFormat) -> Option<u32> {
        match format {
            wgpu::TextureFormat::Rgba8Unorm => Some(12), // NATIVEBUFFER_PIXEL_FMT_RGBA_8888
            wgpu::TextureFormat::Bgra8Unorm => Some(20), // NATIVEBUFFER_PIXEL_FMT_BGRA_8888
            wgpu::TextureFormat::Rgba16Float => Some(39), // NATIVEBUFFER_PIXEL_FMT_RGBA16_FLOAT
            _ => None,
        }
    }

    pub(super) unsafe fn alloc(size: [u32; 2], format: u32) -> Result<*mut c_void, String> {
        let config = Config {
            width: size[0] as i32,
            height: size[1] as i32,
            format: format as i32,
            usage: USAGE,
            stride: 0,
        };
        let buffer = unsafe { OH_NativeBuffer_Alloc(&config) };
        if buffer.is_null() {
            return Err(format!(
                "OH_NativeBuffer_Alloc failed for a {}x{} canvas slot",
                size[0], size[1]
            ));
        }
        Ok(buffer)
    }

    pub(super) unsafe fn release(buffer: *mut c_void) {
        unsafe { OH_NativeBuffer_Unreference(buffer) };
    }
}
