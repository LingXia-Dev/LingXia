//! Textures that are written before any pass clears them.

/// `device.create_texture`, for a texture filled by an upload, a copy, a resolve or a page.
///
/// Intel's Direct3D 12 drivers show stale memory in all-zero blocks of a texture that starts
/// unzeroed, as wgpu's do: there it is made again on zeroed memory. A clear pass is not enough
/// for layers and 3D. Goes with https://github.com/gfx-rs/wgpu/issues/10651.
pub fn create_texture(device: &wgpu::Device, desc: &wgpu::TextureDescriptor<'_>) -> wgpu::Texture {
    create_page_texture(device, desc).0
}

/// `create_texture`, and whether the texture is foreign: not made by wgpu, which then cannot clear
/// it after a pass discards it.
pub(crate) fn create_page_texture(
    device: &wgpu::Device,
    desc: &wgpu::TextureDescriptor<'_>,
) -> (wgpu::Texture, bool) {
    let texture = device.create_texture(desc);
    #[cfg(windows)]
    if let Some(zeroed) = zeroed(device, desc, &texture) {
        return (zeroed, true);
    }
    (texture, false)
}

/// A second `made`, on zeroed memory; `None` where that is not needed, `made` is invalid, or the
/// driver refuses.
#[cfg(windows)]
fn zeroed(
    device: &wgpu::Device,
    desc: &wgpu::TextureDescriptor<'_>,
    made: &wgpu::Texture,
) -> Option<wgpu::Texture> {
    use wgpu::hal::api::Dx12;
    use windows::Win32::Graphics::Direct3D12::{
        D3D12_HEAP_FLAG_NONE, D3D12_HEAP_PROPERTIES, D3D12_HEAP_TYPE_DEFAULT,
        D3D12_RESOURCE_STATE_COMMON, ID3D12Resource,
    };
    const INTEL: u32 = 0x8086;

    let info = device.adapter_info();
    if info.backend != wgpu::Backend::Dx12 || info.vendor != INTEL {
        return None;
    }
    // Only passes fill these, and wgpu clears them first. It cannot clear one it did not make,
    // which it must after a pass discards it.
    if desc.sample_count > 1
        || desc.format.is_depth_stencil_format()
        || desc
            .usage
            .contains(wgpu::TextureUsages::TRANSIENT_ATTACHMENT)
    {
        return None;
    }
    let heap = D3D12_HEAP_PROPERTIES {
        Type: D3D12_HEAP_TYPE_DEFAULT,
        ..Default::default()
    };
    // SAFETY: both hal objects are only read. The new resource has the description of `made`, so
    // it is what `desc` says, and it is in the common state with every byte zero.
    unsafe {
        let mut resource: Option<ID3D12Resource> = None;
        let result = device
            .as_hal::<Dx12>()?
            .raw_device()
            .CreateCommittedResource(
                &heap,
                D3D12_HEAP_FLAG_NONE,
                &made.as_hal::<Dx12>()?.raw_resource().GetDesc(),
                D3D12_RESOURCE_STATE_COMMON,
                None,
                &mut resource,
            );
        if let Err(error) = result {
            log::warn!(target: "lingxia_view", "zeroed texture refused: {error}");
        }
        let texture = wgpu::hal::dx12::Device::texture_from_raw(
            resource?,
            desc.format,
            desc.dimension,
            desc.size,
            desc.mip_level_count,
            desc.sample_count,
            None,
        );
        Some(device.create_texture_from_hal::<Dx12>(
            texture,
            desc,
            wgpu::TextureUses::UNINITIALIZED,
            true,
        ))
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use wgpu::{TextureFormat as Format, TextureUsages as Usage};

    /// On Windows Direct3D 12, as for a window; without one wgpu may pick Vulkan.
    pub(in super::super) fn context() -> super::super::Context {
        if cfg!(windows) {
            super::super::Context::with_backends(wgpu::Backends::DX12)
        } else {
            super::super::Context::default()
        }
    }

    /// Every kind a page can ask for comes back as asked, works in a pass and can be destroyed; a
    /// wrong description is still reported.
    #[test]
    #[ignore = "requires a GPU adapter; run explicitly with --features gpu -- --ignored"]
    fn every_kind_of_texture_comes_back_as_asked() {
        let domain = context();
        let mut context = domain.lock().unwrap();
        let id = pollster::block_on(context.device(None)).expect("GPU adapter required");
        let device = &context.devices[id].device;
        let queue = &context.devices[id].queue;
        let plain = wgpu::TextureDescriptor {
            label: Some("kind"),
            size: wgpu::Extent3d {
                width: 64,
                height: 64,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: Format::Rgba8Unorm,
            usage: Usage::RENDER_ATTACHMENT | Usage::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        };
        let deep = |depth_or_array_layers| wgpu::Extent3d {
            depth_or_array_layers,
            ..plain.size
        };
        let depth = |format| wgpu::TextureDescriptor {
            format,
            ..plain.clone()
        };
        let kinds = [
            plain.clone(),
            wgpu::TextureDescriptor {
                view_formats: &[Format::Rgba8UnormSrgb],
                ..plain.clone()
            },
            wgpu::TextureDescriptor {
                size: deep(6),
                mip_level_count: 7,
                ..plain.clone()
            },
            wgpu::TextureDescriptor {
                size: deep(8),
                dimension: wgpu::TextureDimension::D3,
                ..plain.clone()
            },
            wgpu::TextureDescriptor {
                sample_count: 4,
                ..plain.clone()
            },
            depth(Format::Depth16Unorm),
            depth(Format::Depth24Plus),
            depth(Format::Depth24PlusStencil8),
            depth(Format::Depth32Float),
        ];
        for desc in &kinds {
            let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
            let texture = create_texture(device, desc);
            #[cfg(windows)]
            {
                let info = device.adapter_info();
                let intel = info.backend == wgpu::Backend::Dx12 && info.vendor == 0x8086;
                let uploaded = desc.sample_count == 1 && !desc.format.is_depth_stencil_format();
                assert_eq!(
                    zeroed(device, desc, &texture).is_some(),
                    intel && uploaded,
                    "{desc:?}"
                );
            }
            assert_eq!(
                (texture.size(), texture.format(), texture.usage()),
                (desc.size, desc.format, desc.usage)
            );
            let solid = desc.dimension == wgpu::TextureDimension::D3;
            let view = texture.create_view(&wgpu::TextureViewDescriptor {
                format: desc.view_formats.first().copied(),
                dimension: (!solid).then_some(wgpu::TextureViewDimension::D2),
                mip_level_count: Some(1),
                array_layer_count: Some(1),
                ..Default::default()
            });
            let mut encoder = device.create_command_encoder(&Default::default());
            let store = wgpu::StoreOp::Store;
            let color = wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: solid.then_some(3),
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store,
                },
            };
            let depth = wgpu::RenderPassDepthStencilAttachment {
                view: &view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store,
                }),
                stencil_ops: desc
                    .format
                    .has_stencil_aspect()
                    .then_some(wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store,
                    }),
            };
            let is_depth = desc.format.is_depth_stencil_format();
            let colors = [Some(color)];
            encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: if is_depth { &[] } else { &colors },
                depth_stencil_attachment: is_depth.then_some(depth),
                ..Default::default()
            });
            queue.submit([encoder.finish()]);
            texture.destroy();
            let error = pollster::block_on(scope.pop());
            assert!(error.is_none(), "{desc:?}: {error:?}");
        }

        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        create_texture(
            device,
            &wgpu::TextureDescriptor {
                mip_level_count: 9,
                ..plain
            },
        );
        assert!(pollster::block_on(scope.pop()).is_some());
    }
}
