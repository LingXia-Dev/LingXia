use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

#[derive(Default)]
pub(crate) struct ImageTextures {
    images: HashMap<usize, (Arc<vello_gpu::Pixmap>, wgpu::TextureView)>,
}

impl ImageTextures {
    pub(crate) fn clear(&mut self) {
        self.images.clear();
    }

    /// Supply the full frame's live images, including bitmap glyphs discovered
    /// while encoding its passes. Cache identity owns the Pixmap allocation.
    pub(crate) fn bindings(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        pixels: impl IntoIterator<Item = Arc<vello_gpu::Pixmap>>,
    ) -> Result<vello_gpu::TextureBindings, String> {
        let pixels: Vec<_> = pixels.into_iter().collect();
        let wanted: HashSet<_> = pixels
            .iter()
            .map(|pixels| Arc::as_ptr(pixels) as usize)
            .collect();
        self.images.retain(|key, _| wanted.contains(key));
        self.bind_retained(device, queue, pixels)
    }

    /// Upload and bind `pixels` without evicting other cached textures; pair with
    /// [`Self::retain`] once all spans of a composited frame have encoded.
    pub(crate) fn bind_retained(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        pixels: impl IntoIterator<Item = Arc<vello_gpu::Pixmap>>,
    ) -> Result<vello_gpu::TextureBindings, String> {
        let mut bindings = vello_gpu::TextureBindings::new();
        let limit = device.limits().max_texture_dimension_2d;
        for pixels in pixels {
            super::texture_size(pixels.width().into(), pixels.height().into(), limit)?;
            let key = Arc::as_ptr(&pixels) as usize;
            let entry = self.images.entry(key).or_insert_with(|| {
                let size = wgpu::Extent3d {
                    width: pixels.width().into(),
                    height: pixels.height().into(),
                    depth_or_array_layers: 1,
                };
                let texture = super::create_texture(
                    device,
                    &wgpu::TextureDescriptor {
                        label: Some("LingXia image"),
                        size,
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: wgpu::TextureDimension::D2,
                        format: wgpu::TextureFormat::Rgba8Unorm,
                        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                        view_formats: &[],
                        texture_binding_view_dimension: None,
                    },
                );
                queue.write_texture(
                    texture.as_image_copy(),
                    pixels.data_as_u8_slice(),
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(size.width * 4),
                        rows_per_image: Some(size.height),
                    },
                    size,
                );
                (pixels, texture.create_view(&Default::default()))
            });
            bindings.insert(vello_gpu::TextureId(key as u64), entry.1.clone());
        }
        Ok(bindings)
    }

    /// Evict cached textures not present in `pixels`.
    pub(crate) fn retain(&mut self, pixels: impl IntoIterator<Item = Arc<vello_gpu::Pixmap>>) {
        let wanted: HashSet<_> = pixels
            .into_iter()
            .map(|pixels| Arc::as_ptr(&pixels) as usize)
            .collect();
        self.images.retain(|key, _| wanted.contains(key));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHADER: &str = "
        @group(0) @binding(0) var image: texture_2d<f32>;
        @vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
            return vec4(f32(i & 1u) * 4.0 - 1.0, f32(i >> 1u) * 4.0 - 1.0, 0.0, 1.0);
        }
        @fragment fn paint(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
            return textureLoad(image, vec2<u32>(at.xy), 0);
        }
        @fragment fn corner(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
            if (at.x > 16.0 || at.y > 16.0) { discard; }
            return vec4(1.0);
        }";

    fn texture(
        device: &wgpu::Device,
        [width, height]: [u16; 2],
        layers: u32,
        sample_count: u32,
        usage: wgpu::TextureUsages,
    ) -> wgpu::Texture {
        let desc = wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: width.into(),
                height: height.into(),
                depth_or_array_layers: layers,
            },
            mip_level_count: 1,
            sample_count,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage,
            view_formats: &[],
            texture_binding_view_dimension: None,
        };
        super::super::create_texture(device, &desc)
    }

    fn pass(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        view: &wgpu::TextureView,
        resolve_target: Option<&wgpu::TextureView>,
        color: wgpu::Color,
        draw: Option<(&wgpu::RenderPipeline, Option<&wgpu::BindGroup>)>,
    ) {
        let mut encoder = device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(color),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            if let Some((pipeline, group)) = draw {
                pass.set_pipeline(pipeline);
                if let Some(group) = group {
                    pass.set_bind_group(0, group, &[]);
                }
                pass.draw(0..3, 0..1);
            }
        }
        queue.submit([encoder.finish()]);
    }

    /// Clear texels, uploaded or resolved from four samples, are clear: nothing shows of the
    /// opaque textures whose memory a new one may take over.
    #[test]
    #[ignore = "requires a GPU adapter; run explicitly with --features gpu -- --ignored"]
    fn clear_texels_show_nothing_of_textures_dropped_before() {
        use wgpu::TextureUsages as Usage;
        let domain = super::super::zeroed::tests::context();
        let mut context = domain.lock().unwrap();
        let id = pollster::block_on(context.device(None)).expect("GPU adapter required");
        let device = &context.devices[id].device;
        let queue = &context.devices[id].queue;
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: None,
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let pipeline = |entry_point, count, blend| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: None,
                layout: None,
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("vs"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: Default::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState {
                    count,
                    ..Default::default()
                },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(entry_point),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: wgpu::TextureFormat::Rgba8Unorm,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let paint = pipeline(
            "paint",
            1,
            Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
        );
        let corner = pipeline("corner", 4, None);
        let mut images = ImageTextures::default();
        let mut wrong = Vec::new();
        for round in 0..200_u16 {
            let size = [150 + round * 37 % 300, 100 + round * 13 % 160];
            let bytes = usize::from(size[0]) * usize::from(size[1]) * 4;
            for _ in 0..3 {
                let mut opaque = vello_gpu::Pixmap::new(size[0], size[1]);
                opaque.data_as_u8_slice_mut().fill(255);
                images
                    .bind_retained(device, queue, [Arc::new(opaque)])
                    .unwrap();
                let target = texture(device, size, 1, 1, Usage::RENDER_ATTACHMENT);
                let view = target.create_view(&Default::default());
                pass(device, queue, &view, None, wgpu::Color::RED, None);
            }
            images.clear();

            let mut mark = vello_gpu::Pixmap::new(size[0], size[1]);
            mark.data_as_u8_slice_mut()[..4].fill(255);
            let mark = Arc::new(mark);
            images.bind_retained(device, queue, [mark.clone()]).unwrap();
            let uploaded = images.images[&(Arc::as_ptr(&mark) as usize)].1.clone();
            let layered = texture(device, size, 3, 1, Usage::TEXTURE_BINDING | Usage::COPY_DST);
            queue.write_texture(
                layered.as_image_copy(),
                &mark.data_as_u8_slice().repeat(3),
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(u32::from(size[0]) * 4),
                    rows_per_image: Some(size[1].into()),
                },
                layered.size(),
            );
            let layered = layered.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2),
                base_array_layer: 2,
                array_layer_count: Some(1),
                ..Default::default()
            });
            let resolved = texture(
                device,
                size,
                1,
                1,
                Usage::RENDER_ATTACHMENT | Usage::TEXTURE_BINDING,
            )
            .create_view(&Default::default());
            let samples = texture(device, size, 1, 4, Usage::RENDER_ATTACHMENT)
                .create_view(&Default::default());
            pass(
                device,
                queue,
                &samples,
                Some(&resolved),
                wgpu::Color::TRANSPARENT,
                Some((&corner, None)),
            );
            for (kind, view) in [
                ("uploaded", &uploaded),
                ("layered", &layered),
                ("resolved", &resolved),
            ] {
                let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: None,
                    layout: &paint.get_bind_group_layout(0),
                    entries: &[wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(view),
                    }],
                });
                let shown = texture(
                    device,
                    size,
                    1,
                    1,
                    Usage::RENDER_ATTACHMENT | Usage::COPY_SRC,
                );
                pass(
                    device,
                    queue,
                    &shown.create_view(&Default::default()),
                    None,
                    wgpu::Color::BLUE,
                    Some((&paint, Some(&group))),
                );
                let read = super::super::read_texture(device, queue, &shown).unwrap();
                assert_eq!(read.len(), bytes);
                assert_eq!(read[..4], [255; 4], "what is drawn shows");
                let row = usize::from(size[0]) * 4;
                let clear = read
                    .chunks(row)
                    .skip(16)
                    .flat_map(|row| row.as_chunks::<4>().0);
                let bad = clear.filter(|pixel| **pixel != [0, 0, 255, 255]).count();
                if bad > 0 {
                    wrong.push(format!("round {round}: {kind} {size:?}, {bad} pixels"));
                }
            }
        }
        assert!(wrong.is_empty(), "{} wrong: {wrong:#?}", wrong.len());
    }
}
