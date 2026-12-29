//! Dual Kawase Blur (downsample + upsample pyramid) for Liquid Glass backdrops.
//!
//! Complies with `renderer_limits()` (`downlevel_webgl2_defaults()`):
//! 1 sampled texture, 1 linear sampler, 1 uniform buffer per pass.

use wgpu::util::DeviceExt;

/// Maximum pyramid depth (1/2 -> 1/4 -> 1/8 -> 1/16).
pub const MAX_KAWASE_ITERATIONS: usize = 4;

/// Choose `(iterations, offset)` for a desired blur radius in device pixels.
pub fn schedule(blur_radius: f32) -> (usize, f32) {
    let r = blur_radius.clamp(0.0, 256.0);
    if r <= 1.5 {
        (1, 0.5)
    } else if r <= 8.0 {
        (2, (r / 6.0).clamp(0.6, 1.5))
    } else if r <= 24.0 {
        (3, (r / 14.0).clamp(0.85, 1.8))
    } else {
        (4, (r / 28.0).clamp(1.0, 2.2))
    }
}

/// Compute the mip pyramid sizes `[(w/2, h/2), (w/4, h/4), ...]` for `iterations` levels.
pub fn mip_sizes(width: u16, height: u16, iterations: usize) -> Vec<(u16, u16)> {
    let levels = iterations.clamp(1, MAX_KAWASE_ITERATIONS);
    let mut out = Vec::with_capacity(levels);
    let mut w = width;
    let mut h = height;
    for _ in 0..levels {
        w = (w / 2).max(1);
        h = (h / 2).max(1);
        out.push((w, h));
    }
    out
}

pub struct KawaseBlurPass {
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    downsample: wgpu::RenderPipeline,
    upsample: wgpu::RenderPipeline,
}

impl KawaseBlurPass {
    pub fn new(device: &wgpu::Device) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("LingXia kawase bindings"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: wgpu::BufferSize::new(16),
                    },
                    count: None,
                },
            ],
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("LingXia kawase sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            ..Default::default()
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("LingXia kawase layout"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let shader = device.create_shader_module(wgpu::include_wgsl!("kawase.wgsl"));
        let make = |entry: &str, label: &str| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vertex"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: wgpu::TextureFormat::Rgba8Unorm,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        Self {
            downsample: make("downsample", "LingXia kawase downsample"),
            upsample: make("upsample", "LingXia kawase upsample"),
            layout,
            sampler,
        }
    }

    /// Encodes the full Dual Kawase downsample + upsample chain from `source` through `mips`.
    /// Upon completion, `mips[0]` holds the final blurred half-resolution image.
    pub fn apply(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        source: &wgpu::Texture,
        mips: &[&wgpu::Texture],
        offset: f32,
    ) -> Result<(), String> {
        if mips.is_empty() || mips.len() > MAX_KAWASE_ITERATIONS {
            return Err("VIEW_FILTER: invalid kawase mip count".into());
        }
        let valid_tex = |tex: &wgpu::Texture, usage: wgpu::TextureUsages| {
            tex.format() == wgpu::TextureFormat::Rgba8Unorm
                && tex.dimension() == wgpu::TextureDimension::D2
                && tex.depth_or_array_layers() == 1
                && tex.sample_count() == 1
                && tex.mip_level_count() == 1
                && tex.usage().contains(usage)
        };
        if !valid_tex(source, wgpu::TextureUsages::TEXTURE_BINDING) {
            return Err("VIEW_FILTER: invalid kawase source texture".into());
        }
        for mip in mips {
            if !valid_tex(
                mip,
                wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT,
            ) {
                return Err("VIEW_FILTER: invalid kawase mip texture".into());
            }
        }

        // Downsample: source -> mips[0] -> mips[1] -> ... -> mips[k-1]
        let mut prev = source;
        for dst in mips {
            self.step(device, encoder, &self.downsample, prev, dst, offset);
            prev = dst;
        }

        // Upsample: mips[k-1] -> mips[k-2] -> ... -> mips[0]
        for i in (0..mips.len().saturating_sub(1)).rev() {
            self.step(
                device,
                encoder,
                &self.upsample,
                mips[i + 1],
                mips[i],
                offset,
            );
        }
        Ok(())
    }

    fn step(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        pipeline: &wgpu::RenderPipeline,
        src: &wgpu::Texture,
        dst: &wgpu::Texture,
        offset: f32,
    ) {
        let src_w = src.width().max(1) as f32;
        let src_h = src.height().max(1) as f32;
        let dst_w = dst.width().max(1) as f32;
        let dst_h = dst.height().max(1) as f32;
        let params: [f32; 4] = [
            (0.5 / src_w) * offset,
            (0.5 / src_h) * offset,
            1.0 / dst_w,
            1.0 / dst_h,
        ];
        let mut bytes = [0u8; 16];
        for (i, v) in params.iter().enumerate() {
            bytes[i * 4..i * 4 + 4].copy_from_slice(&v.to_ne_bytes());
        }
        let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("LingXia kawase params"),
            contents: &bytes,
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let src_view = src.create_view(&Default::default());
        let dst_view = dst.create_view(&Default::default());
        let bindings = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("LingXia kawase input"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&src_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: uniform.as_entire_binding(),
                },
            ],
        });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("LingXia kawase pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &dst_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &bindings, &[]);
        pass.draw(0..3, 0..1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kawase_schedule_and_mip_sizes_clamp_cleanly() {
        assert_eq!(schedule(1.0).0, 1);
        assert_eq!(schedule(6.0).0, 2);
        assert_eq!(schedule(20.0).0, 3);
        assert_eq!(schedule(48.0).0, 4);
        assert_eq!(mip_sizes(128, 64, 3), vec![(64, 32), (32, 16), (16, 8)]);
        assert_eq!(mip_sizes(3, 2, 4), vec![(1, 1), (1, 1), (1, 1), (1, 1)]);
    }
}
