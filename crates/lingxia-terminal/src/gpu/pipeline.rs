//! Shared `wgpu` + WGSL instanced quad renderer for Windows (DX12/DirectComposition)
//! and macOS (Metal/`CAMetalLayer`).
//!
//! Every cell background, glyph, sprite, rule, cursor, selection, scrollbar, and Kitty
//! image is rendered by one branchless instanced quad pipeline. Colors are linear in the
//! instance buffer and the render target uses `Bgra8UnormSrgb` views so blending happens
//! in linear light and hardware encodes sRGB on write.

use std::collections::HashMap;
#[cfg(any(windows, target_vendor = "apple"))]
use std::ffi::c_void;
use std::mem::size_of;
#[cfg(any(windows, target_vendor = "apple"))]
use std::ptr::NonNull;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use super::atlas::{ATLAS_SIDE, GlyphAtlas};
use super::scene::{
    DrawBatch, Quad, TextureId, decode_png_premultiplied_bgra_srgb, srgb_to_linear,
};

const SHADER: &str = r#"
struct FrameUniform {
    viewport: vec2<f32>,
    // Atlas UVs are relative to its largest size; the texture may be shorter.
    uv_scale: vec2<f32>,
};

@group(0) @binding(0) var<uniform> frame: FrameUniform;
@group(1) @binding(0) var tex: texture_2d<f32>;
@group(1) @binding(1) var tex_sampler: sampler;

struct Instance {
    @location(0) rect: vec4<f32>,
    @location(1) color: vec4<f32>,
    @location(2) uv: vec4<f32>,
    @location(3) params: vec4<f32>,
};

struct Fragment {
    @builtin(position) position: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) colored: f32,
    @location(3) coverage_exponent: f32,
};

@vertex
fn vs_main(instance: Instance, @builtin(vertex_index) vertex: u32) -> Fragment {
    let corner = vec2<f32>(f32(vertex & 1u), f32((vertex >> 1u) & 1u));
    let pos = instance.rect.xy + corner * instance.rect.zw;
    var out: Fragment;
    out.position = vec4<f32>(
        pos.x / frame.viewport.x * 2.0 - 1.0,
        1.0 - pos.y / frame.viewport.y * 2.0,
        0.0,
        1.0,
    );
    out.color = instance.color;
    out.uv = mix(instance.uv.xy, instance.uv.zw, corner) * frame.uv_scale;
    out.colored = instance.params.x;
    out.coverage_exponent = instance.params.y;
    return out;
}

fn srgb_to_linear_vec3(c: vec3<f32>) -> vec3<f32> {
    let lo = c / 12.92;
    let hi = pow((c + vec3<f32>(0.055)) / 1.055, vec3<f32>(2.4));
    return select(hi, lo, c <= vec3<f32>(0.04045));
}

@fragment
fn ps_main(in: Fragment) -> @location(0) vec4<f32> {
    let texel = textureSample(tex, tex_sampler, in.uv);
    // 0.0: coverage glyph or solid fill (alpha-tinted by linear run color).
    if (in.colored < 0.5) {
        let exp = select(1.0, in.coverage_exponent, in.coverage_exponent > 0.0);
        let alpha = pow(texel.a, exp);
        return in.color * alpha;
    }
    // 1.0: sRGB texture (Kitty image) already decoded to linear by hardware.
    if (in.colored < 1.5) {
        return texel;
    }
    // 2.0: premultiplied-sRGB color glyph (emoji) in the Bgra8Unorm atlas;
    // decode sRGB -> linear once so the Bgra8UnormSrgb target does not double-encode.
    if (texel.a <= 0.0) {
        return vec4<f32>(0.0);
    }
    let straight_srgb = clamp(texel.rgb / texel.a, vec3<f32>(0.0), vec3<f32>(1.0));
    let linear_rgb = srgb_to_linear_vec3(straight_srgb) * texel.a;
    return vec4<f32>(linear_rgb, texel.a);
}
"#;

const TARGET_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Bgra8UnormSrgb;
const SURFACE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Bgra8Unorm;
const INITIAL_INSTANCE_CAPACITY: usize = 4096;

struct DeviceSlot {
    /// The driver was updated or the adapter removed; nothing made from it works any more.
    lost: Arc<AtomicBool>,
    adapter: wgpu::Adapter,
    device: wgpu::Device,
    queue: wgpu::Queue,
}

/// Process-wide (or caller-owned) `wgpu` instance and device domain shared across
/// terminal panes and splits.
pub struct GpuContext {
    instance: Mutex<wgpu::Instance>,
    device: Mutex<Option<Arc<DeviceSlot>>>,
}

impl Default for GpuContext {
    fn default() -> Self {
        Self::new()
    }
}

impl GpuContext {
    pub fn shared() -> Arc<Self> {
        static SHARED: OnceLock<Arc<GpuContext>> = OnceLock::new();
        SHARED.get_or_init(|| Arc::new(Self::new())).clone()
    }

    pub fn new() -> Self {
        Self {
            instance: Mutex::new(Self::new_instance()),
            device: Mutex::new(None),
        }
    }

    fn new_instance() -> wgpu::Instance {
        let backends = wgpu::Backends::from_env().unwrap_or_else(|| {
            if cfg!(windows) {
                wgpu::Backends::DX12
            } else if cfg!(target_vendor = "apple") {
                wgpu::Backends::METAL
            } else {
                wgpu::Backends::default()
            }
        });
        wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends,
            flags: wgpu::InstanceFlags::empty().with_env(),
            backend_options: wgpu::BackendOptions::from_env_or_default(),
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        })
    }

    /// The instance to create a surface with. A new one after the device was lost: the old one
    /// still lists the adapters as they were.
    fn instance(&self) -> wgpu::Instance {
        let mut slot = self
            .device
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut instance = self
            .instance
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if slot.as_ref().is_some_and(|slot| slot.is_lost()) {
            *slot = None;
            *instance = Self::new_instance();
        }
        instance.clone()
    }

    fn ensure_device(
        &self,
        compatible_surface: Option<&wgpu::Surface<'_>>,
    ) -> Result<Arc<DeviceSlot>, String> {
        let mut slot = self
            .device
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(existing) = slot.as_ref()
            && !existing.is_lost()
            && compatible_surface.is_none_or(|s| existing.adapter.is_surface_supported(s))
        {
            return Ok(existing.clone());
        }

        let instance = self
            .instance
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        let adapter = request_adapter(&instance, compatible_surface)?;
        let available = adapter.limits();
        let required_limits = wgpu::Limits {
            // The default million views is a 61 MB D3D12 descriptor heap committed up front.
            max_non_sampler_bindings: 65_536,
            ..wgpu::Limits::downlevel_webgl2_defaults()
        }
        .using_resolution(available.clone())
        .using_alignment(available);
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("LingXia Terminal GPU"),
            required_features: wgpu::Features::empty(),
            required_limits,
            // `Performance` suballocates from 128 MB (GPU) and 64 MB (host) blocks.
            memory_hints: wgpu::MemoryHints::MemoryUsage,
            ..Default::default()
        }))
        .map_err(|error| format!("terminal GPU device unavailable: {error}"))?;

        let lost = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&lost);
        device.set_device_lost_callback(move |reason, message| {
            log::warn!("terminal GPU device lost ({reason:?}): {message}");
            flag.store(true, Ordering::Release);
        });
        // By default an error ends the app, and a lost device brings several.
        device.on_uncaptured_error(Arc::new(|error: wgpu::Error| {
            log::error!("terminal GPU error: {error}");
        }));

        let created = Arc::new(DeviceSlot {
            lost,
            adapter,
            device,
            queue,
        });
        *slot = Some(created.clone());
        Ok(created)
    }
}

impl DeviceSlot {
    fn is_lost(&self) -> bool {
        self.lost.load(Ordering::Acquire)
    }

    fn check(&self) -> Result<(), String> {
        if self.is_lost() {
            return Err("terminal GPU device lost".into());
        }
        Ok(())
    }
}

fn request_adapter(
    instance: &wgpu::Instance,
    compatible_surface: Option<&wgpu::Surface<'_>>,
) -> Result<wgpu::Adapter, String> {
    for fallback in [false, true] {
        let options = wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            force_fallback_adapter: fallback,
            compatible_surface,
            ..Default::default()
        };
        if let Ok(adapter) = pollster::block_on(instance.request_adapter(&options)) {
            return Ok(adapter);
        }
    }
    Err("no compatible terminal GPU adapter found".into())
}

struct UploadedTexture {
    _texture: wgpu::Texture,
    nearest_bind_group: wgpu::BindGroup,
    linear_bind_group: wgpu::BindGroup,
}

/// How the pipeline makes the textures it uploads to. A host passes its own where the driver needs
/// more than `wgpu::Device::create_texture`.
pub type CreateTexture = fn(&wgpu::Device, &wgpu::TextureDescriptor<'_>) -> wgpu::Texture;

/// Instanced quad render pipeline, glyph atlas texture, and uploaded Kitty/overlay textures.
pub struct TerminalPipeline {
    device: wgpu::Device,
    queue: wgpu::Queue,
    create_texture: CreateTexture,
    pipeline: wgpu::RenderPipeline,
    texture_bind_group_layout: wgpu::BindGroupLayout,
    frame_buffer: wgpu::Buffer,
    frame_bind_group: wgpu::BindGroup,
    atlas_frame_buffer: wgpu::Buffer,
    atlas_frame_bind_group: wgpu::BindGroup,
    instances: wgpu::Buffer,
    capacity: usize,
    nearest_sampler: wgpu::Sampler,
    linear_sampler: wgpu::Sampler,
    atlas: GlyphAtlas,
    atlas_texture: wgpu::Texture,
    atlas_bind_group: wgpu::BindGroup,
    next_texture_id: u64,
    textures: HashMap<TextureId, UploadedTexture>,
}

impl TerminalPipeline {
    pub fn new(surface: &GpuSurface, create_texture: CreateTexture) -> Self {
        let slot = &surface.slot;
        Self::from_device(slot.device.clone(), slot.queue.clone(), create_texture)
    }

    /// Create a pipeline without a window surface (for offscreen rendering and GPU tests).
    pub fn new_headless(ctx: &GpuContext) -> Result<Self, String> {
        let slot = ctx.ensure_device(None)?;
        Ok(Self::from_device(
            slot.device.clone(),
            slot.queue.clone(),
            wgpu::Device::create_texture,
        ))
    }

    /// Render a frame to an offscreen `Bgra8UnormSrgb` target and return tightly packed BGRA8.
    pub fn render_offscreen_bgra(
        &mut self,
        width: u32,
        height: u32,
        clear_rgb: u32,
        quads: &[Quad],
        batches: &[DrawBatch],
    ) -> Result<Vec<u8>, String> {
        let width = width.max(1);
        let height = height.max(1);
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded_bytes_per_row = (width * 4).div_ceil(align) * align;
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("terminal offscreen target"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: SURFACE_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[TARGET_FORMAT],
            texture_binding_view_dimension: None,
        });
        let srgb_view = texture.create_view(&wgpu::TextureViewDescriptor {
            format: Some(TARGET_FORMAT),
            ..Default::default()
        });
        let staging = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("terminal offscreen staging"),
            size: u64::from(padded_bytes_per_row) * u64::from(height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("terminal offscreen encoder"),
            });
        self.encode_pass(
            &mut encoder,
            &srgb_view,
            width as f32,
            height as f32,
            clear_rgb,
            quads,
            batches,
        );
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &staging,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_bytes_per_row),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit(Some(encoder.finish()));

        let slice = staging.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = tx.send(result);
        });
        let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
        rx.recv()
            .map_err(|_| "offscreen buffer map channel closed".to_string())?
            .map_err(|error| format!("offscreen buffer map failed: {error}"))?;

        let mapped = slice
            .get_mapped_range()
            .map_err(|error| format!("offscreen buffer map range failed: {error}"))?;
        let row_bytes = (width * 4) as usize;
        let stride = padded_bytes_per_row as usize;
        let mut pixels = vec![0u8; row_bytes * height as usize];
        for row in 0..height as usize {
            let src = &mapped[row * stride..row * stride + row_bytes];
            let dst = &mut pixels[row * row_bytes..(row + 1) * row_bytes];
            dst.copy_from_slice(src);
        }
        drop(mapped);
        staging.unmap();
        Ok(pixels)
    }

    fn from_device(
        device: wgpu::Device,
        queue: wgpu::Queue,
        create_texture: CreateTexture,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("LingXia terminal quad shader"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });

        let frame_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("terminal frame uniform layout"),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: wgpu::BufferSize::new(16),
                    },
                    count: None,
                }],
            });

        let texture_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("terminal texture layout"),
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
                ],
            });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("terminal quad pipeline layout"),
            bind_group_layouts: &[
                Some(&frame_bind_group_layout),
                Some(&texture_bind_group_layout),
            ],
            immediate_size: 0,
        });

        let instance_layout = wgpu::VertexBufferLayout {
            array_stride: size_of::<Quad>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &[
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x4,
                    offset: 0,
                    shader_location: 0,
                },
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x4,
                    offset: 16,
                    shader_location: 1,
                },
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x4,
                    offset: 32,
                    shader_location: 2,
                },
                wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x4,
                    offset: 48,
                    shader_location: 3,
                },
            ],
        };

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("terminal quad pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(instance_layout)],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("ps_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: TARGET_FORMAT,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: None,
                unclipped_depth: false,
                polygon_mode: wgpu::PolygonMode::Fill,
                conservative: false,
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let (frame_buffer, frame_bind_group) = create_frame(&device, &frame_bind_group_layout);
        let (atlas_frame_buffer, atlas_frame_bind_group) =
            create_frame(&device, &frame_bind_group_layout);

        let instances = create_instance_buffer(&device, INITIAL_INSTANCE_CAPACITY);

        let nearest_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("terminal glyph point sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            ..Default::default()
        });

        let linear_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("terminal image linear sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            ..Default::default()
        });

        let atlas = GlyphAtlas::new();
        let (atlas_texture, atlas_bind_group) = create_atlas_texture(
            create_texture,
            &device,
            &texture_bind_group_layout,
            &nearest_sampler,
            atlas.rows(),
        );

        Self {
            device,
            queue,
            create_texture,
            pipeline,
            texture_bind_group_layout,
            frame_buffer,
            frame_bind_group,
            atlas_frame_buffer,
            atlas_frame_bind_group,
            instances,
            capacity: INITIAL_INSTANCE_CAPACITY,
            nearest_sampler,
            linear_sampler,
            atlas,
            atlas_texture,
            atlas_bind_group,
            next_texture_id: 1,
            textures: HashMap::new(),
        }
    }

    pub fn atlas(&self) -> &GlyphAtlas {
        &self.atlas
    }

    pub fn atlas_mut(&mut self) -> &mut GlyphAtlas {
        &mut self.atlas
    }

    pub fn solid_uv(&self) -> [f32; 4] {
        self.atlas.solid_uv()
    }

    pub fn reset_glyphs(&mut self) {
        self.atlas.reset();
    }

    /// Reclaim a full atlas at a clean frame boundary before building new quads.
    pub fn prepare_frame(&mut self) -> bool {
        self.atlas.prepare_frame()
    }

    /// Upload premultiplied BGRA8 texels and return an opaque [`TextureId`].
    /// Set `srgb = true` when texels are sRGB-encoded (e.g. decoded Kitty PNGs).
    pub fn upload_bgra_texture(
        &mut self,
        width: u32,
        height: u32,
        pixels: &[u8],
        srgb: bool,
    ) -> TextureId {
        let format = if srgb {
            wgpu::TextureFormat::Bgra8UnormSrgb
        } else {
            wgpu::TextureFormat::Bgra8Unorm
        };
        let texture = (self.create_texture)(
            &self.device,
            &wgpu::TextureDescriptor {
                label: Some("terminal uploaded texture"),
                size: wgpu::Extent3d {
                    width: width.max(1),
                    height: height.max(1),
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
                texture_binding_view_dimension: None,
            },
        );
        self.queue.write_texture(
            texture.as_image_copy(),
            pixels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * 4),
                rows_per_image: Some(height),
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let nearest_bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("terminal texture nearest bind group"),
            layout: &self.texture_bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.nearest_sampler),
                },
            ],
        });
        let linear_bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("terminal texture linear bind group"),
            layout: &self.texture_bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.linear_sampler),
                },
            ],
        });
        let id = TextureId(self.next_texture_id);
        self.next_texture_id += 1;
        self.textures.insert(
            id,
            UploadedTexture {
                _texture: texture,
                nearest_bind_group,
                linear_bind_group,
            },
        );
        id
    }

    /// Decode a Kitty PNG into premultiplied sRGB BGRA8 and upload it as a texture.
    pub fn upload_png_texture(&mut self, png: &[u8]) -> Result<(TextureId, u32, u32), String> {
        let (width, height, bgra) = decode_png_premultiplied_bgra_srgb(png)?;
        let id = self.upload_bgra_texture(width, height, &bgra, true);
        Ok((id, width, height))
    }

    pub fn remove_texture(&mut self, id: TextureId) {
        self.textures.remove(&id);
    }

    fn flush_atlas(&mut self) {
        let Some(rows) = self.atlas.take_dirty_rows() else {
            return;
        };
        if self.atlas_texture.height() != self.atlas.rows() {
            (self.atlas_texture, self.atlas_bind_group) = create_atlas_texture(
                self.create_texture,
                &self.device,
                &self.texture_bind_group_layout,
                &self.nearest_sampler,
                self.atlas.rows(),
            );
        }
        let row_count = rows.end - rows.start;
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.atlas_texture,
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x: 0,
                    y: rows.start,
                    z: 0,
                },
                aspect: wgpu::TextureAspect::All,
            },
            self.atlas.row_slice(rows),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(ATLAS_SIDE * 4),
                rows_per_image: Some(row_count),
            },
            wgpu::Extent3d {
                width: ATLAS_SIDE,
                height: row_count,
                depth_or_array_layers: 1,
            },
        );
    }

    fn encode_pass(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        width: f32,
        height: f32,
        clear_rgb: u32,
        quads: &[Quad],
        batches: &[DrawBatch],
    ) {
        self.flush_atlas();
        let atlas_scale = ATLAS_SIDE as f32 / self.atlas.rows() as f32;
        for (buffer, scale) in [
            (&self.frame_buffer, 1.0),
            (&self.atlas_frame_buffer, atlas_scale),
        ] {
            let frame = [width, height, 1.0f32, scale];
            self.queue.write_buffer(buffer, 0, slice_as_bytes(&frame));
        }

        if !quads.is_empty() {
            if quads.len() > self.capacity {
                self.capacity = quads.len().next_power_of_two();
                self.instances = create_instance_buffer(&self.device, self.capacity);
            }
            self.queue
                .write_buffer(&self.instances, 0, slice_as_bytes(quads));
        }

        let clear = srgb_to_linear(clear_rgb);
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("terminal quad pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color {
                        r: f64::from(clear[0]),
                        g: f64::from(clear[1]),
                        b: f64::from(clear[2]),
                        a: f64::from(clear[3]),
                    }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });

        if quads.is_empty() {
            return;
        }

        pass.set_pipeline(&self.pipeline);
        pass.set_viewport(0.0, 0.0, width, height, 0.0, 1.0);
        pass.set_vertex_buffer(0, self.instances.slice(..));

        for batch in batches {
            if batch.range.is_empty() {
                continue;
            }
            let (frame, bind_group) = match batch.texture {
                Some(id) => match self.textures.get(&id) {
                    Some(uploaded) => {
                        let texture = if batch.linear {
                            &uploaded.linear_bind_group
                        } else {
                            &uploaded.nearest_bind_group
                        };
                        (&self.frame_bind_group, texture)
                    }
                    None => continue,
                },
                None => (&self.atlas_frame_bind_group, &self.atlas_bind_group),
            };
            pass.set_bind_group(0, frame, &[]);
            pass.set_bind_group(1, bind_group, &[]);
            pass.draw(0..4, batch.range.start as u32..batch.range.end as u32);
        }
    }
}

fn create_frame(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
) -> (wgpu::Buffer, wgpu::BindGroup) {
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("terminal frame uniform"),
        size: 16,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("terminal frame bind group"),
        layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: buffer.as_entire_binding(),
        }],
    });
    (buffer, bind_group)
}

fn create_atlas_texture(
    create_texture: CreateTexture,
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    rows: u32,
) -> (wgpu::Texture, wgpu::BindGroup) {
    let texture = create_texture(
        device,
        &wgpu::TextureDescriptor {
            label: Some("terminal glyph atlas"),
            size: wgpu::Extent3d {
                width: ATLAS_SIDE,
                height: rows,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Bgra8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        },
    );
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("terminal glyph atlas bind group"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    });
    (texture, bind_group)
}

struct ReadbackTarget {
    texture: wgpu::Texture,
    srgb_view: wgpu::TextureView,
    staging: wgpu::Buffer,
    width: u32,
    height: u32,
    padded_bytes_per_row: u32,
}

/// Platform-neutral `wgpu` surface bound to either a Windows DirectComposition visual
/// or a macOS `CAMetalLayer`, with on-demand offscreen capture for screenshots.
pub struct GpuSurface {
    slot: Arc<DeviceSlot>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    readback: Option<ReadbackTarget>,
}

impl GpuSurface {
    /// Bind a Windows `IDCompositionVisual` to a `wgpu` composition swapchain.
    ///
    /// # Safety
    /// `visual` must be a live `IDCompositionVisual` that outlives the returned `GpuSurface`.
    #[cfg(windows)]
    pub unsafe fn from_composition_visual(
        ctx: &GpuContext,
        visual: NonNull<c_void>,
        width: u32,
        height: u32,
    ) -> Result<Self, String> {
        let surface = unsafe {
            ctx.instance()
                .create_surface_unsafe(wgpu::SurfaceTargetUnsafe::CompositionVisual(
                    visual.as_ptr(),
                ))
        }
        .map_err(|error| format!("create composition surface failed: {error}"))?;
        Self::configure_surface(ctx, surface, width, height)
    }

    /// Bind a macOS `CAMetalLayer` to a `wgpu` Metal surface.
    ///
    /// # Safety
    /// `layer` must be a live `CAMetalLayer` retained for the lifetime of the returned `GpuSurface`.
    #[cfg(target_vendor = "apple")]
    pub unsafe fn from_metal_layer(
        ctx: &GpuContext,
        layer: NonNull<c_void>,
        width: u32,
        height: u32,
    ) -> Result<Self, String> {
        let surface = unsafe {
            ctx.instance()
                .create_surface_unsafe(wgpu::SurfaceTargetUnsafe::CoreAnimationLayer(
                    layer.as_ptr(),
                ))
        }
        .map_err(|error| format!("create Metal layer surface failed: {error}"))?;
        Self::configure_surface(ctx, surface, width, height)
    }

    #[cfg(any(windows, target_vendor = "apple"))]
    fn configure_surface(
        ctx: &GpuContext,
        surface: wgpu::Surface<'static>,
        width: u32,
        height: u32,
    ) -> Result<Self, String> {
        let slot = ctx.ensure_device(Some(&surface))?;
        let caps = surface.get_capabilities(&slot.adapter);
        let alpha_mode = [
            wgpu::CompositeAlphaMode::Opaque,
            wgpu::CompositeAlphaMode::PreMultiplied,
            wgpu::CompositeAlphaMode::PostMultiplied,
            wgpu::CompositeAlphaMode::Inherit,
        ]
        .into_iter()
        .find(|mode| caps.alpha_modes.contains(mode))
        .unwrap_or(wgpu::CompositeAlphaMode::Auto);

        // Prefer Mailbox (`Present(0, 0)` on DX12 flip-model) so high-rate live
        // window resizes never stall the UI thread waiting on DWM frame latency.
        let present_mode = if caps.present_modes.contains(&wgpu::PresentMode::Mailbox) {
            wgpu::PresentMode::Mailbox
        } else {
            wgpu::PresentMode::Fifo
        };
        let max_dim = slot.device.limits().max_texture_dimension_2d.max(1);
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: SURFACE_FORMAT,
            width: width.clamp(1, max_dim),
            height: height.clamp(1, max_dim),
            present_mode,
            color_space: wgpu::SurfaceColorSpace::Auto,
            desired_maximum_frame_latency: 2,
            alpha_mode,
            view_formats: vec![TARGET_FORMAT],
        };
        slot.check()?;
        configure_checked(&surface, &slot.device, &config)?;
        Ok(Self {
            slot,
            surface,
            config,
            readback: None,
        })
    }

    pub fn size(&self) -> (u32, u32) {
        (self.config.width, self.config.height)
    }

    pub fn resize(&mut self, width: u32, height: u32) -> Result<bool, String> {
        let max_dim = self.slot.device.limits().max_texture_dimension_2d.max(1);
        let width = width.clamp(1, max_dim);
        let height = height.clamp(1, max_dim);
        if self.config.width == width && self.config.height == height {
            return Ok(false);
        }
        self.slot.check()?;
        self.config.width = width;
        self.config.height = height;
        // Avoid `push_error_scope` + `block_on` on live WM_SIZE resize steps so
        // resizing never stalls the UI message loop on a GPU validation round-trip.
        self.surface.configure(&self.slot.device, &self.config);
        Ok(true)
    }

    /// Present a frame onto the surface. Returns `Ok(true)` if an `Outdated`
    /// swapchain was reconfigured during acquire (DirectComposition callers must
    /// commit their visual tree when either `resize` or `present` returns `true`).
    pub fn present(
        &mut self,
        pipeline: &mut TerminalPipeline,
        clear_rgb: u32,
        quads: &[Quad],
        batches: &[DrawBatch],
    ) -> Result<bool, String> {
        self.slot.check()?;
        let mut reconfigured = false;
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(texture)
            | wgpu::CurrentSurfaceTexture::Suboptimal(texture) => texture,
            wgpu::CurrentSurfaceTexture::Outdated => {
                self.slot.check()?;
                self.surface.configure(&self.slot.device, &self.config);
                reconfigured = true;
                match self.surface.get_current_texture() {
                    wgpu::CurrentSurfaceTexture::Success(texture)
                    | wgpu::CurrentSurfaceTexture::Suboptimal(texture) => texture,
                    other => return Err(format!("terminal surface acquire failed: {other:?}")),
                }
            }
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                return Ok(false);
            }
            other => return Err(format!("terminal surface acquire failed: {other:?}")),
        };

        let view = frame.texture.create_view(&wgpu::TextureViewDescriptor {
            format: Some(TARGET_FORMAT),
            ..Default::default()
        });
        let mut encoder =
            self.slot
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("terminal present encoder"),
                });
        pipeline.encode_pass(
            &mut encoder,
            &view,
            self.config.width as f32,
            self.config.height as f32,
            clear_rgb,
            quads,
            batches,
        );
        self.slot.queue.submit(Some(encoder.finish()));
        self.slot.queue.present(frame);
        self.slot.check()?;
        Ok(reconfigured)
    }

    /// Re-render the frame into an offscreen BGRA8 sRGB target and read back tightly packed
    /// BGRA8 pixels (used by Windows/macOS screenshot automation).
    pub fn capture_bgra(
        &mut self,
        pipeline: &mut TerminalPipeline,
        clear_rgb: u32,
        quads: &[Quad],
        batches: &[DrawBatch],
    ) -> Result<Vec<u8>, String> {
        let width = self.config.width;
        let height = self.config.height;
        if width == 0 || height == 0 {
            return Err("cannot capture empty terminal surface".into());
        }
        let needs_rebuild = self
            .readback
            .as_ref()
            .is_none_or(|rb| rb.width != width || rb.height != height);
        if needs_rebuild {
            let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
            let unpadded = width * 4;
            let padded_bytes_per_row = unpadded.div_ceil(align) * align;
            let texture = self.slot.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("terminal capture target"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: SURFACE_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[TARGET_FORMAT],
                texture_binding_view_dimension: None,
            });
            let srgb_view = texture.create_view(&wgpu::TextureViewDescriptor {
                format: Some(TARGET_FORMAT),
                ..Default::default()
            });
            let staging = self.slot.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("terminal capture staging"),
                size: u64::from(padded_bytes_per_row) * u64::from(height),
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            self.readback = Some(ReadbackTarget {
                texture,
                srgb_view,
                staging,
                width,
                height,
                padded_bytes_per_row,
            });
        }

        let readback = self.readback.as_ref().expect("populated above");
        let mut encoder =
            self.slot
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("terminal capture encoder"),
                });
        pipeline.encode_pass(
            &mut encoder,
            &readback.srgb_view,
            width as f32,
            height as f32,
            clear_rgb,
            quads,
            batches,
        );
        encoder.copy_texture_to_buffer(
            readback.texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &readback.staging,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(readback.padded_bytes_per_row),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        self.slot.queue.submit(Some(encoder.finish()));

        let slice = readback.staging.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = tx.send(result);
        });
        let _ = self.slot.device.poll(wgpu::PollType::wait_indefinitely());
        rx.recv()
            .map_err(|_| "capture buffer map channel closed".to_string())?
            .map_err(|error| format!("capture buffer map failed: {error}"))?;

        let mapped = slice
            .get_mapped_range()
            .map_err(|error| format!("capture buffer map range failed: {error}"))?;
        let row_bytes = (width * 4) as usize;
        let stride = readback.padded_bytes_per_row as usize;
        let mut pixels = vec![0u8; row_bytes * height as usize];
        for row in 0..height as usize {
            let src = &mapped[row * stride..row * stride + row_bytes];
            let dst = &mut pixels[row * row_bytes..(row + 1) * row_bytes];
            dst.copy_from_slice(src);
        }
        drop(mapped);
        readback.staging.unmap();
        Ok(pixels)
    }
}

fn configure_checked(
    surface: &wgpu::Surface<'_>,
    device: &wgpu::Device,
    config: &wgpu::SurfaceConfiguration,
) -> Result<(), String> {
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    surface.configure(device, config);
    match pollster::block_on(scope.pop()) {
        None => Ok(()),
        Some(error) => Err(format!("terminal surface configure failed: {error}")),
    }
}

fn create_instance_buffer(device: &wgpu::Device, capacity: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("terminal quad instances"),
        size: (capacity * size_of::<Quad>()) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn slice_as_bytes<T: Copy>(data: &[T]) -> &[u8] {
    unsafe { std::slice::from_raw_parts(data.as_ptr().cast::<u8>(), std::mem::size_of_val(data)) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpu::scene::solid_quad;
    use crate::gpu::sprites;

    #[test]
    fn offscreen_wgpu_pipeline_renders_solid_and_sprite_quads() {
        let ctx = GpuContext::new();
        let Ok(mut pipeline) = TerminalPipeline::new_headless(&ctx) else {
            return;
        };

        // Insert a procedural full-block sprite (U+2588) and a colored sRGB emoji
        // bitmap into the atlas, and draw them alongside a solid red quad.
        let block = sprites::draw(0x2588, 1, 16.0, 16.0, 12.0).expect("full block sprite");
        let sprite = pipeline
            .atlas_mut()
            .insert_sprite(
                crate::gpu::sprite_atlas_key(0x2588, 1),
                crate::gpu::SPRITE_STYLE,
                Some(&block),
            )
            .expect("atlas insert");
        // Mid-gray sRGB (0x80, 0x40, 0xC0, 0xFF in BGRA = R:0xC0, G:0x40, B:0x80)
        // must survive the color-glyph (params.x = 2.0) path without double-gamma!
        let mut emoji_pixels = Vec::with_capacity(8 * 8 * 4);
        for _ in 0..64 {
            emoji_pixels.extend_from_slice(&[0x80, 0x40, 0xC0, 0xFF]);
        }
        let emoji_raster = crate::gpu::RasterizedGlyph {
            width: 8,
            height: 8,
            left: 0,
            top: 0,
            colored: true,
            pixels: emoji_pixels,
        };
        let emoji = pipeline
            .atlas_mut()
            .insert_sprite(77, 0, Some(&emoji_raster))
            .expect("emoji insert");
        let solid_uv = pipeline.solid_uv();

        let quads = vec![
            // Solid red square at (4, 4, 16, 16)
            solid_quad(4.0, 4.0, 16.0, 16.0, 0xFF0000, solid_uv),
            // Green full-block sprite at (24, 4, 16, 16)
            Quad {
                rect: [24.0, 4.0, sprite.width, sprite.height],
                color: srgb_to_linear(0x00FF00),
                uv: sprite.uv,
                params: [0.0; 4],
            },
            // Colored emoji at (48, 4, 8, 8)
            Quad {
                rect: [48.0, 4.0, emoji.width, emoji.height],
                color: [1.0; 4],
                uv: emoji.uv,
                params: [2.0, 0.0, 0.0, 0.0],
            },
        ];
        let batches = vec![DrawBatch {
            range: 0..quads.len(),
            texture: None,
            linear: false,
        }];

        let bgra = pipeline
            .render_offscreen_bgra(64, 32, 0x102030, &quads, &batches)
            .expect("offscreen GPU render");
        assert_eq!(bgra.len(), 64 * 32 * 4);

        let pixel = |x: usize, y: usize| -> [u8; 4] {
            let i = (y * 64 + x) * 4;
            [bgra[i], bgra[i + 1], bgra[i + 2], bgra[i + 3]]
        };

        // Corner (0, 0) should be clear color 0x102030 -> BGRA (0x30, 0x20, 0x10, 0xFF)
        let bg = pixel(0, 0);
        assert!(
            bg[0].abs_diff(0x30) <= 2 && bg[1].abs_diff(0x20) <= 2 && bg[2].abs_diff(0x10) <= 2,
            "bg={bg:?}"
        );

        // Red quad center (12, 12) -> BGRA (0, 0, 255, 255)
        let red = pixel(12, 12);
        assert!(red[2] >= 250 && red[1] <= 5 && red[0] <= 5, "red={red:?}");

        // Green sprite center (32, 12) -> BGRA (0, 255, 0, 255)
        let green = pixel(32, 12);
        assert!(
            green[1] >= 250 && green[2] <= 5 && green[0] <= 5,
            "green={green:?}"
        );

        // Colored emoji center (52, 8) -> exact sRGB round-trip BGRA (0x80, 0x40, 0xC0, 0xFF)
        let em = pixel(52, 8);
        assert!(
            em[0].abs_diff(0x80) <= 2 && em[1].abs_diff(0x40) <= 2 && em[2].abs_diff(0xC0) <= 2,
            "emoji double-gamma check failed: got {em:?}, expected [128, 64, 192, 255]"
        );
    }
}
