use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::Instant,
};

thread_local! {
    static SIDE: std::cell::Cell<u16> = const { std::cell::Cell::new(u16::MAX) };
}

/// The largest texture side `device` takes, as far as vello counts.
fn max_side(device: &wgpu::Device) -> u16 {
    u16::try_from(device.limits().max_texture_dimension_2d).unwrap_or(u16::MAX)
}

/// The largest filter layer measured to fit when a scene of `width` x `height` is drawn.
pub(super) fn filter_side(device: &wgpu::Device, width: u16, height: u16) -> u16 {
    filter_room(max_side(device), width.max(height))
}

/// A wide spread must not take textures far larger than the page. A layer can straddle one tile
/// more on each edge than measured, by rounding or where a video's own scene starts.
fn filter_room(device: u16, page: u16) -> u16 {
    let slack = 2 * vello_common::tile::Tile::WIDTH;
    device.min(page.saturating_add(1024).max(4096 + 2 * slack)) - slack
}

/// [`filter_side`] of the scene this thread records.
pub(super) fn recording_side() -> u16 {
    SIDE.get()
}

type State = Option<(vello_gpu::Renderer, vello_gpu::Resources)>;

/// A render call and its staged resource uploads must reach the queue together.
#[derive(Clone, Default)]
pub(crate) struct SceneRenderer {
    state: Arc<Mutex<State>>,
    pub(super) loss: super::device::DeviceLoss,
    /// Atlas age in render calls, advanced past every cached scene on reset.
    renders: Arc<AtomicU64>,
}

/// Glyph atlas pages: 4 MB each at RGBA8, made on demand; a glyph that finds no room is
/// drawn from its outline as without the atlas.
const ATLAS: vello_gpu::AtlasConfig = vello_gpu::AtlasConfig {
    initial_atlas_count: 0,
    max_atlases: 4,
    atlas_size: (1024, 1024),
    auto_grow: true,
    allocation_strategy: vello_gpu::AllocationStrategy::FirstFit,
};

/// Depth attachment view matching `vello_gpu`'s render passes (`Depth24Plus`).
pub(crate) fn depth_texture_view(
    device: &wgpu::Device,
    size: &vello_gpu::RenderSize,
) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("Vello GPU Depth Texture"),
            size: wgpu::Extent3d {
                width: u32::from(size.width.max(1)),
                height: u32::from(size.height.max(1)),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth24Plus,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
        .create_view(&wgpu::TextureViewDescriptor::default())
}

fn created<'a>(
    state: &'a mut State,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    width: u16,
    height: u16,
) -> &'a mut (vello_gpu::Renderer, vello_gpu::Resources) {
    state.get_or_insert_with(|| {
        vello_gpu::Renderer::new_with(
            device,
            queue,
            &vello_gpu::RenderTargetConfig {
                format: wgpu::TextureFormat::Rgba8Unorm,
                width,
                height,
            },
            vello_gpu::RenderSettings::default().with_memory_settings(vello_gpu::MemorySettings {
                glyph_atlas_config: ATLAS,
                layers_config: vello_gpu::LayersConfig {
                    // A filter layer is larger than the frame. Textures still start small
                    // and grow only to the largest layer drawn.
                    max_texture_size: vello_common::geometry::SizeU16::new(max_side(device)),
                    ..Default::default()
                },
            }),
        )
    })
}

pub(crate) struct Target<'a> {
    pub size: vello_gpu::RenderSize,
    pub view: &'a wgpu::TextureView,
    pub depth: Option<&'a wgpu::TextureView>,
    pub init: vello_gpu::TargetInit<'a>,
}

impl SceneRenderer {
    pub(super) fn new(loss: super::device::DeviceLoss) -> Self {
        Self {
            loss,
            ..Self::default()
        }
    }

    /// The renderer's resources (its glyph atlas) while a scene records against them.
    pub(crate) fn with_resources<R>(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        width: u16,
        height: u16,
        record: impl FnOnce(&mut vello_gpu::Resources) -> R,
    ) -> Result<R, String> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| "VIEW_SURFACE: poisoned scene renderer")?;
        self.loss.check()?;
        SIDE.set(filter_side(device, width, height));
        Ok(record(
            &mut created(&mut state, device, queue, width, height).1,
        ))
    }

    /// Builds the renderer and its pipelines ahead of the first scene.
    pub(crate) fn warm(&self, device: &wgpu::Device, queue: &wgpu::Queue) -> Result<(), String> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| "VIEW_SURFACE: poisoned scene renderer")?;
        self.loss.check()?;
        created(&mut state, device, queue, 256, 256);
        Ok(())
    }

    /// The caller excludes every draw from recording through submission. Resetting
    /// Vello shrinks its largest layer pages and upload buffers but drops the atlas
    /// too, so age out every presenter's recorded glyphs before the next draw.
    pub(super) fn shrink(&self) {
        if let Ok(mut state) = self.state.lock()
            && self.loss.check().is_ok()
            && let Some((renderer, resources)) = state.as_mut()
        {
            renderer.reset_and_shrink(resources);
            self.renders
                .fetch_add(super::ATLAS_REFRESH + 1, Ordering::Relaxed);
        }
    }

    pub(crate) fn renders(&self) -> u64 {
        self.renders.load(Ordering::Relaxed)
    }

    /// Returns CPU encode/submit times; does not wait for GPU completion.
    pub(crate) fn draw(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        scene: &vello_gpu::Scene,
        bindings: &vello_gpu::TextureBindings,
        target: Target<'_>,
    ) -> Result<[u64; 2], String> {
        self.draw_after(device, queue, scene, bindings, target, &mut Vec::new())
    }

    pub(crate) fn draw_after(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        scene: &vello_gpu::Scene,
        bindings: &vello_gpu::TextureBindings,
        target: Target<'_>,
        before: &mut Vec<wgpu::CommandBuffer>,
    ) -> Result<[u64; 2], String> {
        let started = Instant::now();
        // Keep shared scratch uploads and submission atomic across page/pass users.
        let mut state = self
            .state
            .lock()
            .map_err(|_| "VIEW_SURFACE: poisoned scene renderer")?;
        self.loss.check()?;
        let (renderer, resources) = created(
            &mut state,
            device,
            queue,
            target.size.width,
            target.size.height,
        );
        self.renders.fetch_add(1, Ordering::Relaxed);
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("LingXia sparse pass"),
        });
        let span = crate::renderer::gpu::timing::begin(&mut encoder);
        let mut options = vello_gpu::RenderOptions::default();
        options.target_init = target.init;
        renderer
            .render(
                scene,
                resources,
                &mut encoder,
                vello_gpu::RenderTarget {
                    view: target.view,
                    depth_view: target.depth,
                },
                bindings,
                options,
            )
            .map_err(|error| error.to_string())?;
        crate::renderer::gpu::timing::end(&mut encoder, span);
        let commands = encoder.finish();
        let encode_us = crate::renderer::micros(started);
        let started = Instant::now();
        // Vello reuses buffers uploaded via queue.write_*. A later render call
        // must not replace those uploads before this scene has been submitted.
        queue.submit(before.drain(..).chain([commands]));
        // A failed submission can leave the staging belt unmapped for the next pass.
        self.loss.check()?;
        Ok([encode_us, crate::renderer::micros(started)])
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_filter_layer_stays_near_the_size_of_its_page() {
        // A phone keeps what 4096 always held, however much its device allows.
        assert_eq!(super::filter_room(16384, 2796), 4096 + 8);
        assert_eq!(super::filter_room(16384, 8192), 8192 + 1024 - 8);
        assert_eq!(super::filter_room(8192, 8192), 8192 - 8);
    }
}
