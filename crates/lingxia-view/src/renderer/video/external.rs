//! A platform buffer (AHardwareBuffer, OH_NativeBuffer) as a texture of a Vulkan device, sharing
//! its memory: video frames and WebGPU canvas slots both come in this way.
use ash::vk;
use std::ffi::c_void;

/// How a buffer is wrapped.
pub(crate) struct External<'a> {
    pub size: [u32; 2],
    pub format: wgpu::TextureFormat,
    pub usage: wgpu::TextureUsages,
    /// Formats views may take besides `format`: the image is made `MUTABLE_FORMAT`.
    pub view_formats: &'a [wgpu::TextureFormat],
    pub label: &'static str,
    /// The state wgpu tracks the texture in at first.
    pub uses: wgpu::TextureUses,
}

impl External<'static> {
    /// A video frame: RGBA8, sampled.
    pub(crate) fn video(size: [u32; 2]) -> Self {
        Self {
            size,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            label: "LingXia video frame",
            uses: wgpu::TextureUses::RESOURCE,
        }
    }
}

/// The Vulkan format of a texture format a buffer can hold.
pub(crate) fn vk_format(format: wgpu::TextureFormat) -> Option<vk::Format> {
    Some(match format {
        wgpu::TextureFormat::Rgba8Unorm => vk::Format::R8G8B8A8_UNORM,
        wgpu::TextureFormat::Rgba8UnormSrgb => vk::Format::R8G8B8A8_SRGB,
        wgpu::TextureFormat::Bgra8Unorm => vk::Format::B8G8R8A8_UNORM,
        wgpu::TextureFormat::Bgra8UnormSrgb => vk::Format::B8G8R8A8_SRGB,
        wgpu::TextureFormat::Rgba16Float => vk::Format::R16G16B16A16_SFLOAT,
        _ => return None,
    })
}

fn vk_usage(usage: wgpu::TextureUsages) -> (vk::ImageUsageFlags, wgpu::TextureUses) {
    let mut vk = vk::ImageUsageFlags::empty();
    let mut uses = wgpu::TextureUses::empty();
    if usage.contains(wgpu::TextureUsages::TEXTURE_BINDING) {
        vk |= vk::ImageUsageFlags::SAMPLED;
        uses |= wgpu::TextureUses::RESOURCE;
    }
    if usage.contains(wgpu::TextureUsages::RENDER_ATTACHMENT) {
        vk |= vk::ImageUsageFlags::COLOR_ATTACHMENT;
        uses |= wgpu::TextureUses::COLOR_TARGET;
    }
    if usage.contains(wgpu::TextureUsages::COPY_SRC) {
        vk |= vk::ImageUsageFlags::TRANSFER_SRC;
        uses |= wgpu::TextureUses::COPY_SRC;
    }
    if usage.contains(wgpu::TextureUsages::COPY_DST) {
        vk |= vk::ImageUsageFlags::TRANSFER_DST;
        uses |= wgpu::TextureUses::COPY_DST;
    }
    (vk, uses)
}

/// What the platform says about a buffer, and the import struct the allocation chains.
struct Platform {
    allocation_size: vk::DeviceSize,
    memory_type_bits: u32,
    handle: vk::ExternalMemoryHandleTypeFlags,
}

#[cfg(target_os = "android")]
unsafe fn platform(
    instance: &ash::Instance,
    device: &ash::Device,
    buffer: *mut c_void,
) -> Result<Platform, String> {
    use ash::android::external_memory_android_hardware_buffer as ahb;
    let loader = ahb::Device::new(instance, device);
    let mut properties = vk::AndroidHardwareBufferPropertiesANDROID::default();
    unsafe { loader.get_android_hardware_buffer_properties(buffer.cast(), &mut properties) }
        .map_err(|e| format!("AHardwareBuffer properties: {e}"))?;
    Ok(Platform {
        allocation_size: properties.allocation_size,
        memory_type_bits: properties.memory_type_bits,
        handle: vk::ExternalMemoryHandleTypeFlags::ANDROID_HARDWARE_BUFFER_ANDROID,
    })
}

// `vulkan_ohos.h`; ash has no binding for `VK_OHOS_external_memory`.
#[cfg(target_env = "ohos")]
#[repr(C)]
struct NativeBufferProperties {
    s_type: vk::StructureType,
    p_next: *mut c_void,
    allocation_size: vk::DeviceSize,
    memory_type_bits: u32,
}
#[cfg(target_env = "ohos")]
#[repr(C)]
struct ImportNativeBufferInfo {
    s_type: vk::StructureType,
    p_next: *const c_void,
    buffer: *mut c_void,
}
#[cfg(target_env = "ohos")]
const NATIVE_BUFFER_PROPERTIES: vk::StructureType = vk::StructureType::from_raw(1000452001);
#[cfg(target_env = "ohos")]
const IMPORT_NATIVE_BUFFER_INFO: vk::StructureType = vk::StructureType::from_raw(1000452003);

#[cfg(target_env = "ohos")]
unsafe fn platform(
    instance: &ash::Instance,
    device: &ash::Device,
    buffer: *mut c_void,
) -> Result<Platform, String> {
    type GetNativeBufferProperties = unsafe extern "system" fn(
        vk::Device,
        *const c_void,
        *mut NativeBufferProperties,
    ) -> vk::Result;
    unsafe {
        let properties_fn = (instance.fp_v1_0().get_device_proc_addr)(
            device.handle(),
            c"vkGetNativeBufferPropertiesOHOS".as_ptr(),
        )
        .ok_or("vkGetNativeBufferPropertiesOHOS is missing")?;
        let properties_fn = std::mem::transmute::<
            unsafe extern "system" fn(),
            GetNativeBufferProperties,
        >(properties_fn);
        let mut properties = NativeBufferProperties {
            s_type: NATIVE_BUFFER_PROPERTIES,
            p_next: std::ptr::null_mut(),
            allocation_size: 0,
            memory_type_bits: 0,
        };
        let result = properties_fn(device.handle(), buffer, &mut properties);
        if result != vk::Result::SUCCESS {
            return Err(format!("OH_NativeBuffer properties: {result}"));
        }
        Ok(Platform {
            allocation_size: properties.allocation_size,
            memory_type_bits: properties.memory_type_bits,
            handle: vk::ExternalMemoryHandleTypeFlags::from_raw(0x2000),
        })
    }
}

/// Imports `buffer` as a texture of `device`, sharing its memory.
///
/// # Safety
/// `buffer` must be a live `AHardwareBuffer*` / `OH_NativeBuffer*` of `desc.size` and
/// `desc.format`, allocated with the GPU usages `desc.usage` needs; the texture holds its own
/// reference to the memory.
pub(crate) unsafe fn import(
    device: &wgpu::Device,
    buffer: *mut c_void,
    desc: &External<'_>,
) -> Result<wgpu::Texture, String> {
    let format = vk_format(desc.format)
        .ok_or_else(|| format!("{:?} has no platform buffer format to import", desc.format))?;
    let (usage, uses) = vk_usage(desc.usage);
    let mutable = desc.view_formats.iter().any(|view| *view != desc.format);
    unsafe {
        let hal = device
            .as_hal::<wgpu::hal::api::Vulkan>()
            .ok_or("not a Vulkan device")?;
        let instance = hal.shared_instance().raw_instance();
        let raw = hal.raw_device();
        let platform = platform(instance, raw, buffer)?;
        let mut external =
            vk::ExternalMemoryImageCreateInfo::default().handle_types(platform.handle);
        let info = vk::ImageCreateInfo::default()
            .push_next(&mut external)
            .flags(if mutable {
                vk::ImageCreateFlags::MUTABLE_FORMAT
            } else {
                vk::ImageCreateFlags::empty()
            })
            .image_type(vk::ImageType::TYPE_2D)
            .format(format)
            .extent(vk::Extent3D {
                width: desc.size[0],
                height: desc.size[1],
                depth: 1,
            })
            .mip_levels(1)
            .array_layers(1)
            .samples(vk::SampleCountFlags::TYPE_1)
            .tiling(vk::ImageTiling::OPTIMAL)
            .usage(usage)
            .sharing_mode(vk::SharingMode::EXCLUSIVE)
            .initial_layout(vk::ImageLayout::UNDEFINED);
        let image = raw
            .create_image(&info, None)
            .map_err(|e| format!("vkCreateImage: {e}"))?;
        let mut dedicated = vk::MemoryDedicatedAllocateInfo::default().image(image);
        #[cfg(target_os = "android")]
        let mut import =
            vk::ImportAndroidHardwareBufferInfoANDROID::default().buffer(buffer.cast());
        #[cfg(target_os = "android")]
        let allocate = vk::MemoryAllocateInfo::default()
            .push_next(&mut import)
            .push_next(&mut dedicated);
        #[cfg(target_env = "ohos")]
        let import = ImportNativeBufferInfo {
            s_type: IMPORT_NATIVE_BUFFER_INFO,
            p_next: std::ptr::null(),
            buffer,
        };
        #[cfg(target_env = "ohos")]
        let allocate = {
            dedicated.p_next = (&import as *const ImportNativeBufferInfo).cast();
            let mut allocate = vk::MemoryAllocateInfo::default();
            allocate.p_next = (&dedicated as *const vk::MemoryDedicatedAllocateInfo).cast();
            allocate
        };
        let allocate = allocate
            .allocation_size(platform.allocation_size)
            .memory_type_index(platform.memory_type_bits.trailing_zeros());
        let memory = match raw.allocate_memory(&allocate, None) {
            Ok(memory) => memory,
            Err(e) => {
                raw.destroy_image(image, None);
                return Err(format!("vkAllocateMemory: {e}"));
            }
        };
        if let Err(e) = raw.bind_image_memory(image, memory, 0) {
            raw.free_memory(memory, None);
            raw.destroy_image(image, None);
            return Err(format!("vkBindImageMemory: {e}"));
        }
        let extent = wgpu::Extent3d {
            width: desc.size[0],
            height: desc.size[1],
            depth_or_array_layers: 1,
        };
        let hal_texture = hal.texture_from_raw(
            image,
            &wgpu::hal::TextureDescriptor {
                label: Some(desc.label),
                size: extent,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: desc.format,
                usage: uses,
                memory_flags: wgpu::hal::MemoryFlags::empty(),
                view_formats: desc.view_formats.to_vec(),
                texture_binding_view_dimension: Some(wgpu::TextureViewDimension::D2),
            },
            None,
            wgpu::hal::vulkan::TextureMemory::Dedicated(memory),
        );
        drop(hal);
        Ok(device.create_texture_from_hal::<wgpu::hal::api::Vulkan>(
            hal_texture,
            &wgpu::TextureDescriptor {
                label: Some(desc.label),
                size: extent,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: desc.format,
                usage: desc.usage,
                view_formats: desc.view_formats,
                texture_binding_view_dimension: None,
            },
            desc.uses,
            true,
        ))
    }
}
