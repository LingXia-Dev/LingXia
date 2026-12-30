//! Single-pass fragment shader pipeline for Liquid Glass refraction, dispersion,
//! `smin` shape union, adaptive legibility, and Fresnel rim specular highlights.
//!
//! Strictly complies with `renderer_limits()` (`downlevel_webgl2_defaults()`):
//! 2 sampled textures, 1 linear sampler, 1 uniform buffer, 0 storage buffers/compute.

use crate::scene::glass::{GlassShape, MAX_GLASS_SHAPES, ResolvedGlassMaterial};
use wgpu::util::DeviceExt;

const UNIFORM_FLOATS: usize = 24 + MAX_GLASS_SHAPES * 8 + 12;
const UNIFORM_BYTES: usize = UNIFORM_FLOATS * 4;

/// Parameters for one [`LiquidGlassPass::apply`] draw, in capture-region local device pixels.
#[derive(Clone, Debug)]
pub struct GlassPassParams {
    pub capture_width: u16,
    pub capture_height: u16,
    /// The pointer's light relative to the capture's origin; without one the rim is lit from above.
    pub light_pos: Option<[f32; 2]>,
    /// Optional press glow `(x, y, radius_px, intensity)` relative to capture origin.
    pub press_glow: [f32; 4],
    /// Polynomial `smin` radius in device px (`0.0` disables smooth union).
    pub merge_k: f32,
    pub material: ResolvedGlassMaterial,
    /// Shapes in capture-region local device coordinates (`1..=MAX_GLASS_SHAPES`).
    pub shapes: Vec<GlassShape>,
}

impl GlassPassParams {
    pub(crate) fn encode_uniforms(&self) -> Result<[u8; UNIFORM_BYTES], String> {
        if self.capture_width == 0 || self.capture_height == 0 {
            return Err("VIEW_FILTER: empty glass capture size".into());
        }
        if self.shapes.is_empty() || self.shapes.len() > MAX_GLASS_SHAPES {
            return Err("VIEW_FILTER: invalid glass shape count".into());
        }
        let mut floats = [0.0f32; UNIFORM_FLOATS];
        let w = f32::from(self.capture_width);
        let h = f32::from(self.capture_height);
        // capture_inv_size
        floats[0] = w;
        floats[1] = h;
        floats[2] = 1.0 / w;
        floats[3] = 1.0 / h;
        // light_merge_count
        floats[4..6].copy_from_slice(&self.light_pos.unwrap_or_default());
        floats[6] = self.merge_k.max(0.0);
        floats[7] = self.shapes.len() as f32;
        // optics
        floats[8] = self.material.refraction;
        floats[9] = self.material.dispersion;
        floats[10] = self.material.edge_width;
        floats[11] = self.material.saturation;
        // tint_color
        floats[12..16].copy_from_slice(&self.material.tint_color);
        // rim_color
        floats[16..20].copy_from_slice(&self.material.rim_color);
        // press_glow
        floats[20..24].copy_from_slice(&self.press_glow);
        // shapes[0..8]
        for (i, shape) in self.shapes.iter().enumerate() {
            let base = 24 + i * 8;
            let [x, y, sw, sh] = shape.bounds;
            let hx = sw * 0.5;
            let hy = sh * 0.5;
            floats[base] = x + hx;
            floats[base + 1] = y + hy;
            floats[base + 2] = hx;
            floats[base + 3] = hy;
            floats[base + 4..base + 8].copy_from_slice(&shape.radii);
        }
        let tail = 24 + MAX_GLASS_SHAPES * 8;
        floats[tail..tail + 2].copy_from_slice(&self.material.text_range);
        floats[tail + 2] = if self.material.lens { 1.0 } else { 0.0 };
        floats[tail + 4] = self.material.pixel_scale;
        floats[tail + 5] = if self.light_pos.is_some() { 1.0 } else { 0.0 };
        if self.material.chrome {
            floats[tail + 7] = 1.0;
            if let Some([x, y, width, height, strength]) = self.material.chrome_lens {
                floats[tail + 6] = strength;
                let [x, y, width, height] =
                    [x, y, width, height].map(|v| v * self.material.pixel_scale);
                let [left, top, _, _] = self.shapes[0].bounds;
                floats[tail + 8..tail + 12].copy_from_slice(&[
                    left + x + width * 0.5,
                    top + y + height * 0.5,
                    width * 0.5,
                    height * 0.5,
                ]);
            }
        }
        let mut bytes = [0u8; UNIFORM_BYTES];
        for (i, value) in floats.iter().enumerate() {
            bytes[i * 4..i * 4 + 4].copy_from_slice(&value.to_ne_bytes());
        }
        Ok(bytes)
    }
}

pub struct LiquidGlassPass {
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    pipeline: wgpu::RenderPipeline,
}

impl LiquidGlassPass {
    pub fn new(device: &wgpu::Device) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("LingXia liquid glass bindings"),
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
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: wgpu::BufferSize::new(UNIFORM_BYTES as u64),
                    },
                    count: None,
                },
            ],
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("LingXia liquid glass sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            ..Default::default()
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("LingXia liquid glass layout"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let shader = device.create_shader_module(wgpu::include_wgsl!("liquid_glass.wgsl"));
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("LingXia liquid glass"),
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
                entry_point: Some("fragment"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        Self {
            layout,
            sampler,
            pipeline,
        }
    }

    /// Renders the Liquid Glass SDF surface into `target` (overwriting it with premultiplied RGBA8).
    /// `sharp_bg` and `target` must match `params.capture_width x params.capture_height`, or
    /// `sharp_bg` be one pixel where the tint hides it;
    /// `blur_bg` may be at any reduced resolution and is bilinearly upsampled by `bg_sampler`.
    pub fn apply(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        sharp_bg: &wgpu::Texture,
        blur_bg: &wgpu::Texture,
        target: &wgpu::Texture,
        params: &GlassPassParams,
    ) -> Result<(), String> {
        let valid_tex = |tex: &wgpu::Texture, usage: wgpu::TextureUsages| {
            tex.format() == wgpu::TextureFormat::Rgba8Unorm
                && tex.dimension() == wgpu::TextureDimension::D2
                && tex.depth_or_array_layers() == 1
                && tex.sample_count() == 1
                && tex.mip_level_count() == 1
                && tex.usage().contains(usage)
        };
        if target == sharp_bg
            || target == blur_bg
            || !valid_tex(sharp_bg, wgpu::TextureUsages::TEXTURE_BINDING)
            || !valid_tex(blur_bg, wgpu::TextureUsages::TEXTURE_BINDING)
            || !valid_tex(target, wgpu::TextureUsages::RENDER_ATTACHMENT)
            || target.width() != u32::from(params.capture_width)
            || target.height() != u32::from(params.capture_height)
            || ![(1, 1), (params.capture_width, params.capture_height)]
                .contains(&(sharp_bg.width() as u16, sharp_bg.height() as u16))
        {
            return Err("VIEW_FILTER: liquid glass textures do not fit".into());
        }
        let bytes = params.encode_uniforms()?;
        let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("LingXia liquid glass uniforms"),
            contents: &bytes,
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let sharp_view = sharp_bg.create_view(&Default::default());
        let blur_view = blur_bg.create_view(&Default::default());
        let target_view = target.create_view(&Default::default());
        let bindings = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("LingXia liquid glass input"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&sharp_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&blur_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: uniform.as_entire_binding(),
                },
            ],
        });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("LingXia liquid glass pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &target_view,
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
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &bindings, &[]);
        pass.draw(0..3, 0..1);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uniform_layout_encodes_shapes_and_text_range() {
        assert_eq!(UNIFORM_BYTES, 400);
        let params = GlassPassParams {
            capture_width: 120,
            capture_height: 80,
            light_pos: Some([60.0, 10.0]),
            press_glow: [0.0; 4],
            merge_k: 12.0,
            material: ResolvedGlassMaterial {
                pixel_scale: 3.0,
                ..ResolvedGlassMaterial::shipped("regular", false)
            },
            shapes: vec![GlassShape::new([10.0, 12.0, 100.0, 56.0], 16.0)],
        };
        let bytes = params.encode_uniforms().unwrap();

        assert_eq!(
            bytes[384..],
            [0; 16],
            "content glass leaves the chrome and lens lanes empty"
        );
        let read_f32 =
            |idx: usize| f32::from_ne_bytes(bytes[idx * 4..idx * 4 + 4].try_into().unwrap());
        assert_eq!([read_f32(88), read_f32(89)], params.material.text_range);
        assert_eq!(read_f32(92), 3.0);
        assert_eq!(read_f32(93), 1.0);
        assert_eq!(params.material.refraction_margin(), 84);
        assert_eq!(read_f32(0), 120.0);
        assert_eq!(read_f32(1), 80.0);
        assert_eq!(read_f32(7), 1.0); // shape_count
        assert_eq!(read_f32(24), 60.0); // cx = 10 + 50
        assert_eq!(read_f32(25), 40.0); // cy = 12 + 28
        assert_eq!(read_f32(26), 50.0); // hx
        assert_eq!(read_f32(27), 28.0); // hy
        assert_eq!(read_f32(28), 16.0); // tl radius

        assert_eq!(read_f32(95), 0.0, "content glass");
        let mut bar = params;
        bar.material.chrome = true;
        bar.material.chrome_lens = Some([2., 1., 16., 14., 1.]);
        let encoded = bar.encode_uniforms().unwrap();
        assert_eq!(encoded[..376], bytes[..376]);
        assert!(bar.material.validate().is_ok());
        for (lane, value) in [1.0_f32, 1.0, 40., 36., 24., 21.].into_iter().enumerate() {
            let start = 376 + lane * 4;
            assert_eq!(encoded[start..start + 4], value.to_ne_bytes());
        }

        let mut held = bar;
        held.material = ResolvedGlassMaterial {
            lens: true,
            ..ResolvedGlassMaterial::shipped("clear", false)
        };
        let encoded = held.encode_uniforms().unwrap();
        assert_eq!(encoded[360..364], 1.0_f32.to_ne_bytes(), "a held thumb");
        assert_eq!(bytes[360..364], [0; 4], "other glass is no lens");
    }
}
