//! Canvas slots on Metal: one private `MTLTexture` on the `MTLDevice` the page device and the UI
//! device share, wrapped by both with `texture_from_raw`, as the video importer wraps frames.
use super::{RingError, RingMemory, SlotDesc};
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_metal::{
    MTLDevice, MTLPixelFormat, MTLStorageMode, MTLTexture, MTLTextureDescriptor, MTLTextureType,
    MTLTextureUsage,
};

pub struct MetalMemory;

/// One slot: the texture, retained here and by each wrap.
pub struct MetalSlot(Retained<ProtocolObject<dyn MTLTexture>>);

// SAFETY: an MTLTexture may be used from any thread; Metal objects are thread-safe.
unsafe impl Send for MetalSlot {}
unsafe impl Sync for MetalSlot {}

fn pixel_format(format: wgpu::TextureFormat) -> Option<MTLPixelFormat> {
    Some(match format {
        wgpu::TextureFormat::Bgra8Unorm => MTLPixelFormat::BGRA8Unorm,
        wgpu::TextureFormat::Rgba8Unorm => MTLPixelFormat::RGBA8Unorm,
        wgpu::TextureFormat::Rgba16Float => MTLPixelFormat::RGBA16Float,
        _ => return None,
    })
}

fn wrap(
    slot: &MetalSlot,
    device: &wgpu::Device,
    desc: &SlotDesc,
    usage: wgpu::TextureUsages,
    view_formats: &[wgpu::TextureFormat],
    uses: wgpu::TextureUses,
    cleared: bool,
) -> wgpu::Texture {
    let [width, height] = desc.size;
    // SAFETY: the texture is a 2D, one-layer, one-mip texture of `desc.format` at `desc.size`,
    // made on this device's MTLDevice; the wrap retains it.
    unsafe {
        let hal = wgpu::hal::metal::Device::texture_from_raw(
            slot.0.clone(),
            desc.format,
            MTLTextureType::Type2D,
            1,
            1,
            wgpu::hal::CopyExtent {
                width,
                height,
                depth: 1,
            },
            None,
        );
        device.create_texture_from_hal::<wgpu::hal::api::Metal>(
            hal,
            &wgpu::TextureDescriptor {
                label: Some("LingXia canvas slot"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: desc.format,
                usage,
                view_formats,
                texture_binding_view_dimension: None,
            },
            uses,
            cleared,
        )
    }
}

impl RingMemory for MetalMemory {
    type Slot = MetalSlot;
    type PageBinding = ();

    fn alloc(&self, device: &wgpu::Device, desc: &SlotDesc) -> Result<MetalSlot, RingError> {
        let format = pixel_format(desc.format).ok_or_else(|| {
            RingError::Failed(format!("{:?} is not a canvas slot format", desc.format))
        })?;
        // SAFETY: the hal device is read only to reach its MTLDevice.
        let hal = unsafe { device.as_hal::<wgpu::hal::api::Metal>() }
            .ok_or_else(|| RingError::Failed("the page device is not a Metal device".into()))?;
        let raw = hal.raw_device();
        let descriptor = MTLTextureDescriptor::new();
        descriptor.setPixelFormat(format);
        // SAFETY: plain size setters on a fresh descriptor.
        unsafe {
            descriptor.setWidth(desc.size[0] as usize);
            descriptor.setHeight(desc.size[1] as usize);
        }
        descriptor.setStorageMode(MTLStorageMode::Private);
        let mut usage = MTLTextureUsage::RenderTarget | MTLTextureUsage::ShaderRead;
        if desc.usage.contains(wgpu::TextureUsages::STORAGE_BINDING) {
            usage |= MTLTextureUsage::ShaderWrite;
        }
        // A `-srgb` view of the slot needs it made for views of another format.
        if !desc.view_formats.is_empty() {
            usage |= MTLTextureUsage::PixelFormatView;
        }
        descriptor.setUsage(usage);
        let texture = raw
            .newTextureWithDescriptor(&descriptor)
            .ok_or_else(|| RingError::Failed("Metal made no canvas slot texture".into()))?;
        Ok(MetalSlot(texture))
    }

    fn wrap_page(
        &self,
        slot: &MetalSlot,
        device: &wgpu::Device,
        desc: &SlotDesc,
    ) -> Result<(wgpu::Texture, ()), RingError> {
        // The page renders into it (and the opaque alpha pass does), whatever else it asked.
        let usage = desc.usage | wgpu::TextureUsages::RENDER_ATTACHMENT;
        Ok((
            wrap(
                slot,
                device,
                desc,
                usage,
                &desc.view_formats,
                // Marked initialized: wgpu cannot lazily clear a texture made from hal memory.
                // The ring clears each frame's slot itself (`clear_slot`).
                wgpu::TextureUses::UNINITIALIZED,
                true,
            ),
            (),
        ))
    }

    fn wrap_ui(
        &self,
        slot: &MetalSlot,
        device: &wgpu::Device,
        desc: &SlotDesc,
    ) -> Result<wgpu::Texture, RingError> {
        // Sampled by the compositor, copied by captures.
        Ok(wrap(
            slot,
            device,
            desc,
            wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
            &[],
            wgpu::TextureUses::RESOURCE,
            true,
        ))
    }

    fn end_frame(
        &self,
        _: &MetalSlot,
        _: &(),
        _: &wgpu::Texture,
        _: &wgpu::Device,
        _: &wgpu::Queue,
    ) -> Result<(), RingError> {
        Ok(())
    }

    fn release_page(&self, _: &MetalSlot, _: &wgpu::Device, _: ()) {}
}
