//! Canvas slots on Direct3D 12: one committed `ID3D12Resource` on a shared default heap, shared
//! between the page device and the UI device via an NT handle (`CreateSharedHandle` /
//! `OpenSharedHandle`), so a frame reaches the compositor with no copy.
use super::{RingError, RingMemory, SlotDesc};
use windows::Win32::Foundation::{CloseHandle, GENERIC_ALL, HANDLE};
use windows::Win32::Graphics::Direct3D12::{
    D3D12_CPU_PAGE_PROPERTY_UNKNOWN, D3D12_HEAP_FLAG_SHARED, D3D12_HEAP_PROPERTIES,
    D3D12_HEAP_TYPE_DEFAULT, D3D12_MEMORY_POOL_UNKNOWN, D3D12_RESOURCE_DESC,
    D3D12_RESOURCE_DIMENSION_TEXTURE2D, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
    D3D12_RESOURCE_FLAG_ALLOW_SIMULTANEOUS_ACCESS, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
    D3D12_RESOURCE_STATE_COMMON, D3D12_TEXTURE_LAYOUT_UNKNOWN, ID3D12Resource,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_TYPELESS, DXGI_FORMAT_B8G8R8A8_UNORM,
    DXGI_FORMAT_R8G8B8A8_TYPELESS, DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_FORMAT_R16G16B16A16_FLOAT,
    DXGI_SAMPLE_DESC,
};

pub struct Dx12Memory;

/// One slot: an NT shared handle to a committed D3D12 texture on a shared heap.
///
/// The handle holds a kernel reference to the shared allocation, so the memory outlives the
/// creating page device if that device is lost while the compositor still displays the slot.
pub struct Dx12Slot(HANDLE);

// SAFETY: an NT shared handle may be opened and closed from any thread.
unsafe impl Send for Dx12Slot {}
unsafe impl Sync for Dx12Slot {}

impl Drop for Dx12Slot {
    fn drop(&mut self) {
        // SAFETY: `self.0` is owned by this slot.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

fn dxgi_format(format: wgpu::TextureFormat, mutable: bool) -> Option<DXGI_FORMAT> {
    Some(match (format, mutable) {
        (wgpu::TextureFormat::Bgra8Unorm, false) => DXGI_FORMAT_B8G8R8A8_UNORM,
        (wgpu::TextureFormat::Bgra8Unorm, true) => DXGI_FORMAT_B8G8R8A8_TYPELESS,
        (wgpu::TextureFormat::Rgba8Unorm, false) => DXGI_FORMAT_R8G8B8A8_UNORM,
        (wgpu::TextureFormat::Rgba8Unorm, true) => DXGI_FORMAT_R8G8B8A8_TYPELESS,
        (wgpu::TextureFormat::Rgba16Float, _) => DXGI_FORMAT_R16G16B16A16_FLOAT,
        _ => return None,
    })
}

fn wrap(
    slot: &Dx12Slot,
    device: &wgpu::Device,
    desc: &SlotDesc,
    usage: wgpu::TextureUsages,
    view_formats: &[wgpu::TextureFormat],
    uses: wgpu::TextureUses,
    cleared: bool,
) -> Result<wgpu::Texture, RingError> {
    let [width, height] = desc.size;
    let size = wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
    // SAFETY: the hal device is read only to open the slot's shared handle on this D3D12 device.
    let resource: ID3D12Resource = unsafe {
        let hal = device
            .as_hal::<wgpu::hal::api::Dx12>()
            .ok_or_else(|| RingError::Failed("the device is not a Direct3D 12 device".into()))?;
        let mut resource: Option<ID3D12Resource> = None;
        hal.raw_device()
            .OpenSharedHandle(slot.0, &mut resource)
            .map_err(|err| RingError::Failed(format!("D3D12 OpenSharedHandle failed: {err}")))?;
        resource.ok_or_else(|| {
            RingError::Failed("D3D12 OpenSharedHandle returned no resource".into())
        })?
    };
    // SAFETY: `resource` is a 2D, one-layer, one-mip texture of `desc.format` at `desc.size`,
    // opened on this device's ID3D12Device.
    unsafe {
        let hal = wgpu::hal::dx12::Device::texture_from_raw(
            resource,
            desc.format,
            wgpu::TextureDimension::D2,
            size,
            1,
            1,
            None,
        );
        Ok(device.create_texture_from_hal::<wgpu::hal::api::Dx12>(
            hal,
            &wgpu::TextureDescriptor {
                label: Some("LingXia canvas slot"),
                size,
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
        ))
    }
}

impl RingMemory for Dx12Memory {
    type Slot = Dx12Slot;
    type PageBinding = ();

    fn alloc(&self, device: &wgpu::Device, desc: &SlotDesc) -> Result<Dx12Slot, RingError> {
        let format = dxgi_format(desc.format, !desc.view_formats.is_empty()).ok_or_else(|| {
            RingError::Failed(format!("{:?} is not a canvas slot format", desc.format))
        })?;
        let mut flags =
            D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET | D3D12_RESOURCE_FLAG_ALLOW_SIMULTANEOUS_ACCESS;
        if desc.usage.contains(wgpu::TextureUsages::STORAGE_BINDING) {
            flags |= D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS;
        }
        let heap = D3D12_HEAP_PROPERTIES {
            Type: D3D12_HEAP_TYPE_DEFAULT,
            CPUPageProperty: D3D12_CPU_PAGE_PROPERTY_UNKNOWN,
            MemoryPoolPreference: D3D12_MEMORY_POOL_UNKNOWN,
            CreationNodeMask: 0,
            VisibleNodeMask: 0,
        };
        let resource_desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Alignment: 0,
            Width: u64::from(desc.size[0]),
            Height: desc.size[1],
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: format,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Layout: D3D12_TEXTURE_LAYOUT_UNKNOWN,
            Flags: flags,
        };
        // SAFETY: the hal device is read only to allocate a shared committed texture and export
        // its NT handle.
        let handle = unsafe {
            let hal = device.as_hal::<wgpu::hal::api::Dx12>().ok_or_else(|| {
                RingError::Failed("the page device is not a Direct3D 12 device".into())
            })?;
            let raw = hal.raw_device();
            let mut resource: Option<ID3D12Resource> = None;
            raw.CreateCommittedResource(
                &heap,
                D3D12_HEAP_FLAG_SHARED,
                &resource_desc,
                D3D12_RESOURCE_STATE_COMMON,
                None,
                &mut resource,
            )
            .map_err(|err| {
                RingError::Failed(format!("D3D12 CreateCommittedResource failed: {err}"))
            })?;
            let resource = resource.ok_or_else(|| {
                RingError::Failed("D3D12 CreateCommittedResource returned no resource".into())
            })?;
            raw.CreateSharedHandle(&resource, None, GENERIC_ALL.0, None)
                .map_err(|err| {
                    RingError::Failed(format!("D3D12 CreateSharedHandle failed: {err}"))
                })?
        };
        Ok(Dx12Slot(handle))
    }

    fn wrap_page(
        &self,
        slot: &Dx12Slot,
        device: &wgpu::Device,
        desc: &SlotDesc,
    ) -> Result<(wgpu::Texture, ()), RingError> {
        // The page renders into it (and the opaque alpha pass does), and `end_frame` transitions
        // it to the sampled state the UI import assumes.
        let usage = desc.usage
            | wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::TEXTURE_BINDING;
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
            )?,
            (),
        ))
    }

    fn wrap_ui(
        &self,
        slot: &Dx12Slot,
        device: &wgpu::Device,
        desc: &SlotDesc,
    ) -> Result<wgpu::Texture, RingError> {
        // Sampled by the compositor, copied by captures.
        wrap(
            slot,
            device,
            desc,
            wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
            &[],
            wgpu::TextureUses::RESOURCE,
            true,
        )
    }

    fn end_frame(
        &self,
        _slot: &Dx12Slot,
        _binding: &(),
        page: &wgpu::Texture,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> Result<(), RingError> {
        let mut encoder = device.create_command_encoder(&Default::default());
        // The two devices track states apart: the page leaves the frame in the sampled state the
        // UI device's import assumes.
        encoder.transition_resources(
            std::iter::empty(),
            std::iter::once(wgpu::TextureTransition {
                texture: page,
                selector: None,
                state: wgpu::TextureUses::RESOURCE,
            }),
        );
        queue.submit([encoder.finish()]);
        Ok(())
    }

    fn release_page(&self, _: &Dx12Slot, _: &wgpu::Device, _: ()) {}
}
