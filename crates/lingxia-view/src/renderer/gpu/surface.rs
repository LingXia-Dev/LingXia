use std::sync::{Arc, Mutex, Weak};

pub(super) const LEASE_LIMIT: &str = "VIEW_COMPOSITE: live texture leases exceed budget";

pub(crate) use crate::scene::composite::lease_budget;

/// Whether one composition texture may be `width`×`height`: a frame-sized layer always fits
/// (an unfolded or tablet screen is past 16 MiB), within the device's texture limit.
fn leasable(width: u16, height: u16, frame_bytes: u64, max_side: u32) -> bool {
    let bytes = u64::from(width) * u64::from(height) * 4;
    width > 0
        && height > 0
        && u32::from(width.max(height)) <= max_side
        && bytes <= frame_bytes.max(16 * 1024 * 1024)
}

#[derive(Clone)]
struct Texture {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
}

impl Texture {
    fn bytes(&self) -> u64 {
        u64::from(self.texture.width()) * u64::from(self.texture.height()) * 4
    }
}

/// Frames an unused texture waits for another use: a page that goes on drawing with less gives the
/// memory back. One at rest keeps it until it draws again or hides.
pub(super) const IDLE_FRAMES: u64 = 120;

struct State {
    /// Unused textures, the longest unused first, with the frame that last used each.
    free: Vec<(Texture, u64)>,
    frame: u64,
    bytes: u64,
    budget: u64,
    frame_bytes: u64,
    generation: u64,
    allocations: u64,
    reuses: u64,
}

impl Default for State {
    fn default() -> Self {
        Self {
            free: Vec::new(),
            frame: 0,
            bytes: 0,
            budget: lease_budget(0, 0),
            frame_bytes: 0,
            generation: 0,
            allocations: 0,
            reuses: 0,
        }
    }
}

/// RGBA bytes plus depth texture/pixel counts; not total driver allocations.
#[derive(Clone, Copy, Debug)]
pub struct TextureStats {
    pub bytes: u64,
    pub idle_bytes: u64,
    pub allocations: u64,
    pub reuses: u64,
    pub depth_textures: usize,
    pub depth_pixels: u64,
    pub depth_allocations: u64,
}

struct Lease {
    resource: Texture,
    pool: Weak<Mutex<State>>,
    generation: u64,
}

impl Drop for Lease {
    fn drop(&mut self) {
        if let Some(pool) = self.pool.upgrade() {
            // Dropped while unwinding too: a poisoned pool must not panic a second time.
            let mut pool = pool.lock().unwrap_or_else(|p| p.into_inner());
            if pool.generation == self.generation {
                let frame = pool.frame;
                pool.free.push((self.resource.clone(), frame));
            } else {
                pool.bytes -= self.resource.bytes();
            }
        }
    }
}

/// Keep this lease (or its clone) alive until the last use has been submitted.
/// Cloning a raw texture handle does not extend the pool lease.
#[derive(Clone)]
pub struct Surface {
    lease: Arc<Lease>,
    pub(super) flattened: crate::scene::composite::Flattened,
    /// Temporary lease pressure forced more flattening than the frame budget.
    pub(super) refit: bool,
}

impl Surface {
    pub fn texture(&self) -> &wgpu::Texture {
        &self.lease.resource.texture
    }
    pub(crate) fn same(&self, other: &Surface) -> bool {
        Arc::ptr_eq(&self.lease, &other.lease)
    }
    pub(crate) fn view(&self) -> &wgpu::TextureView {
        &self.lease.resource.view
    }
    pub(crate) fn size(&self) -> vello_gpu::RenderSize {
        vello_gpu::RenderSize {
            width: self.texture().width() as u16,
            height: self.texture().height() as u16,
        }
    }
}

#[derive(Default)]
pub(crate) struct Pool {
    state: Arc<Mutex<State>>,
}

impl State {
    fn idle_bytes(&self) -> u64 {
        self.free.iter().map(|(texture, _)| texture.bytes()).sum()
    }

    /// Drops the unused textures last used before `frame`.
    fn drop_idle(&mut self, frame: u64) {
        let kept = self.free.partition_point(|(_, used)| *used < frame);
        for (texture, _) in self.free.drain(..kept) {
            self.bytes -= texture.bytes();
        }
    }
}

impl Pool {
    /// Drops every unused texture; the ones still leased are dropped when they return.
    pub(crate) fn clear(&mut self) {
        self.release_idle();
        self.state.lock().unwrap().generation += 1;
    }

    /// Drops every unused texture.
    pub(crate) fn release_idle(&mut self) {
        self.state.lock().unwrap().drop_idle(u64::MAX);
    }

    /// Starts a frame of `width`×`height`: sizes the budget and lets go of what frames stopped using.
    pub(crate) fn start_frame(&mut self, width: u16, height: u16) {
        let mut state = self.state.lock().unwrap();
        state.budget = lease_budget(width, height);
        // The absolute budget can hold fewer than leaseFrames full-size outputs.
        state.frame_bytes = u64::from(width) * u64::from(height) * 4;
        state.frame += 1;
        let oldest = state.frame.saturating_sub(IDLE_FRAMES);
        state.drop_idle(oldest);
    }

    /// Bytes a new plan may still lease: the budget less what earlier frames hold.
    pub(crate) fn available(&self) -> u64 {
        let state = self.state.lock().unwrap();
        state
            .budget
            .saturating_sub(state.bytes - state.idle_bytes())
    }

    #[cfg(test)]
    pub(super) fn hold_outputs(&mut self, bytes: u64) {
        let mut state = self.state.lock().unwrap();
        assert!(state.free.is_empty());
        state.bytes = bytes;
    }

    pub(crate) fn stats(&self) -> TextureStats {
        let state = self.state.lock().unwrap();
        TextureStats {
            bytes: state.bytes,
            idle_bytes: state.idle_bytes(),
            allocations: state.allocations,
            reuses: state.reuses,
            depth_textures: 0,
            depth_pixels: 0,
            depth_allocations: 0,
        }
    }

    pub(crate) fn lease(
        &mut self,
        device: &wgpu::Device,
        width: u16,
        height: u16,
    ) -> Result<Surface, String> {
        let bytes = u64::from(width) * u64::from(height) * 4;
        let mut state = self.state.lock().unwrap();
        let max_side = device.limits().max_texture_dimension_2d;
        if !leasable(width, height, state.frame_bytes, max_side) {
            return Err(format!(
                "VIEW_COMPOSITE: a {width}x{height} layer is past what this frame and device allow \
                 ({max_side} px a side)"
            ));
        }
        let resource = if let Some(index) = state.free.iter().rposition(|(entry, _)| {
            entry.texture.width() == u32::from(width) && entry.texture.height() == u32::from(height)
        }) {
            state.reuses += 1;
            state.free.remove(index).0
        } else {
            while state.bytes + bytes > state.budget {
                if state.free.is_empty() {
                    return Err(LEASE_LIMIT.into());
                }
                // `Lease::drop` appends to `free`, so index 0 is the oldest unused texture
                // (e.g. a stale root surface from an earlier resize step), keeping active
                // filter/scratch textures warm at the tail.
                let (evicted, _) = state.free.remove(0);
                state.bytes -= evicted.bytes();
            }
            let texture = super::create_texture(
                device,
                &wgpu::TextureDescriptor {
                    label: Some("LingXia composition surface"),
                    size: wgpu::Extent3d {
                        width: width as u32,
                        height: height as u32,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                        | wgpu::TextureUsages::TEXTURE_BINDING
                        | wgpu::TextureUsages::COPY_SRC
                        | wgpu::TextureUsages::COPY_DST,
                    view_formats: &[],
                    texture_binding_view_dimension: None,
                },
            );
            let view = texture.create_view(&Default::default());
            state.bytes += bytes;
            state.allocations += 1;
            Texture { texture, view }
        };
        Ok(Surface {
            flattened: Default::default(),
            refit: false,
            lease: Arc::new(Lease {
                resource,
                pool: Arc::downgrade(&self.state),
                generation: state.generation,
            }),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RETINA: (u16, u16) = (2092, 1576);

    #[test]
    fn lease_budget_scales_with_the_frame() {
        let frame = u64::from(RETINA.0) * u64::from(RETINA.1) * 4;
        assert!(lease_budget(RETINA.0, RETINA.1) >= 5 * frame);
        assert_eq!(lease_budget(390, 844), 64 * 1024 * 1024);
        assert_eq!(
            lease_budget(4096, 4096),
            crate::protocol::limits::COMPOSITE_BYTES as u64
        );
    }

    #[test]
    fn a_frame_sized_layer_is_leasable_on_large_screens() {
        let max = crate::viewport::MAX_SIDE;
        let limit = u32::from(max);
        for (width, height) in [
            (2224, 2496),
            (2732, 2048),
            RETINA,
            (1080, 2504),
            (5120, 2880),
            (6016, 3384),
            (7680, 4320),
            (max, max),
        ] {
            let mut pool = Pool::default();
            pool.start_frame(width, height);
            let state = pool.state.lock().unwrap();
            assert!(
                leasable(width, height, state.frame_bytes, limit),
                "{width}x{height}"
            );
            assert!(state.frame_bytes <= state.budget);
        }
        assert!(!leasable(0, 10, 0, limit));
        assert!(!leasable(2224, 2496, 2224 * 2496 * 4, 2048));
        assert!(!leasable(4096, 4096, 1080 * 2504 * 4, limit));
    }

    #[test]
    #[ignore = "requires a GPU adapter; run explicitly with --features gpu -- --ignored"]
    fn retina_frames_keep_five_leases_and_flatten_past_the_rest() {
        use crate::scene::composite::{Layer, Plan, Step};
        let domain = crate::renderer::gpu::Context::default();
        let mut context = domain.lock().unwrap();
        let id = pollster::block_on(context.device(None)).expect("GPU adapter required");
        let device = &context.devices[id].device;
        let mut compositor = crate::renderer::gpu::composite::Compositor::new(device);
        let nested = |depth| {
            let mut steps = vec![Step::Push(Layer::Opacity(0.5)); depth];
            steps.push(Step::Draw(0..1));
            steps.extend(vec![Step::Pop; depth]);
            steps
        };
        let (plan, _) = Plan::flattened(RETINA.0, RETINA.1, 1, nested(4)).unwrap();
        let (plan, pressure) = compositor.fit(plan, false);
        assert!(!pressure);
        assert_eq!(plan.flattened_layers().len(), 0);
        let held: Vec<_> = (0..5)
            .map(|_| compositor.lease(device, RETINA.0, RETINA.1).unwrap())
            .collect();
        assert!(!compositor.budget_warned(), "the first frame fit");
        // With five frames held, the next plan flattens to the room left, warning once.
        let (refit, pressure) = compositor.fit(
            Plan::flattened(RETINA.0, RETINA.1, 1, nested(4)).unwrap().0,
            false,
        );
        assert!(pressure && refit.flattened_layers().len() > 0);
        assert!(refit.working_bytes() < plan.working_bytes());
        assert!(compositor.budget_warned());
        drop(held);
        // Held only by the backdrop cache, the same textures yield to the frame.
        let cached = (0..5)
            .map(|_| compositor.lease(device, RETINA.0, RETINA.1).unwrap())
            .collect();
        compositor.cache_backdrops(cached);
        let (restored, pressure) = compositor.fit(
            Plan::flattened(RETINA.0, RETINA.1, 1, nested(4)).unwrap().0,
            false,
        );
        assert!(!pressure);
        assert_eq!(restored.flattened_layers().len(), 0);
        assert!(compositor.cached_backdrops().0 < 5);
    }

    #[test]
    #[ignore = "requires a GPU adapter; run explicitly with --features gpu -- --ignored"]
    fn textures_the_page_stops_using_are_let_go() {
        let domain = crate::renderer::gpu::Context::default();
        let mut context = domain.lock().unwrap();
        let id = pollster::block_on(context.device(None)).expect("GPU adapter required");
        let device = &context.devices[id].device;
        let mut pool = Pool::default();
        pool.start_frame(400, 800);
        drop(pool.lease(device, 400, 800).unwrap());
        drop(pool.lease(device, 64, 64).unwrap());
        for _ in 0..IDLE_FRAMES {
            pool.start_frame(400, 800);
            drop(pool.lease(device, 64, 64).unwrap());
        }
        assert_eq!(pool.stats().bytes, 400 * 800 * 4 + 64 * 64 * 4);
        pool.start_frame(400, 800);
        assert_eq!(pool.stats().bytes, 64 * 64 * 4, "the one still used stays");
        pool.release_idle();
        assert_eq!(pool.stats().bytes, 0);
    }
}
