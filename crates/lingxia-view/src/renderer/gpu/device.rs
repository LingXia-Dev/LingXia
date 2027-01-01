//! wgpu instance, devices and window surfaces, requested at what the renderer binds.

use crate::renderer::sentinel;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use wgpu::util::TextureBlitter;

#[derive(Clone, Default)]
pub(super) struct DeviceLoss(Arc<AtomicBool>);

impl DeviceLoss {
    fn observe(&self, reason: wgpu::DeviceLostReason) {
        if reason == wgpu::DeviceLostReason::Unknown {
            self.0.store(true, Ordering::Release);
        }
    }

    pub(super) fn check(&self) -> Result<(), String> {
        if self.0.load(Ordering::Acquire) {
            return Err(super::DEVICE_LOST.into());
        }
        Ok(())
    }
}

#[test]
fn loss_reaches_every_presenter_before_the_next_staged_upload() {
    let context = super::Context::default();
    let first = super::Presenter::headless(context.clone()).unwrap();
    let second = super::Presenter::headless(context.clone()).unwrap();
    let (device, queue) = first.device_queue().unwrap();
    let signal = context.lock().unwrap().devices[first.device_id]
        .loss
        .clone();
    signal.observe(wgpu::DeviceLostReason::Unknown);
    assert!(matches!(first.device_queue(), Err(error) if error == super::DEVICE_LOST));
    let result: Result<(), String> =
        second
            .renderer
            .with_resources(&device, &queue, 16, 16, |_| {
                panic!("a renderer used a lost device")
            });
    assert_eq!(result, Err(super::DEVICE_LOST.into()));
}

#[test]
fn only_an_unexpected_loss_invalidates_a_devices_renderers() {
    let loss = DeviceLoss::default();
    let renderer = loss.clone();
    loss.observe(wgpu::DeviceLostReason::Destroyed);
    assert!(renderer.check().is_ok());
    loss.observe(wgpu::DeviceLostReason::Unknown);
    assert_eq!(renderer.check().unwrap_err(), super::DEVICE_LOST);
    assert!(DeviceLoss::default().check().is_ok());
}

/// What the renderer's pipelines bind, at most per stage: five sampled textures, one
/// sampler, one uniform buffer, four bind groups, no storage buffers or compute. The least
/// texture side is what a decoded image needs; a larger page needs a device that has more.
pub(crate) fn renderer_limits() -> wgpu::Limits {
    wgpu::Limits {
        max_texture_dimension_1d: 4096,
        max_texture_dimension_2d: crate::scene::image::MAX_DIMENSION,
        // D3D12 commits one shader-visible descriptor heap of this many views up front: the
        // default million is 61 MB of RAM on an integrated GPU for a few hundred live views.
        max_non_sampler_bindings: 65_536,
        ..wgpu::Limits::downlevel_webgl2_defaults()
    }
}

fn device_limits(available: wgpu::Limits) -> wgpu::Limits {
    // Keep the adapter's resolution for padded filters and stacked video layers.
    renderer_limits()
        .using_resolution(available.clone())
        .using_alignment(available)
}

/// Which renderer limits `adapter` falls short of, as `name has < needed`.
pub(crate) fn shortfall(adapter: &wgpu::Limits) -> Vec<String> {
    let mut missing = Vec::new();
    renderer_limits().check_limits_with_fail_fn(adapter, false, |name, needed, has| {
        missing.push(format!("{name} {has} < {needed}"))
    });
    missing
}

pub(crate) struct Devices {
    pub instance: wgpu::Instance,
    pub devices: Vec<DeviceHandle>,
}

pub(crate) struct DeviceHandle {
    adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub(super) loss: DeviceLoss,
}

const NO_DEVICE: &str = "VIEW_SURFACE: no compatible GPU device";

fn record(adapter: &wgpu::Adapter) -> String {
    super::adapter_record(&adapter.get_info())
}

/// The page draws on the CPU, and its WebGPU has no adapter.
fn refused(drivers: &str) -> String {
    static TOLD: std::sync::Once = std::sync::Once::new();
    TOLD.call_once(|| {
        log::warn!(target: "lingxia_view", "refused {drivers}: its driver is known to crash; pages draw on the CPU, without WebGPU{}", if cfg!(target_os = "android") { "" } else { " or <video>" });
    });
    crate::webgpu::adapter::publish_none("the graphics driver is known to crash");
    super::DRIVER_BLOCKED.into()
}

impl DeviceHandle {
    pub fn record(&self) -> String {
        record(&self.adapter)
    }

    pub fn adapter(&self) -> &wgpu::Adapter {
        &self.adapter
    }
}

/// A window surface and two offscreen targets: one frame can wait for its vsync while the
/// next is drawn.
pub(crate) struct RenderSurface<'s> {
    pub surface: wgpu::Surface<'s>,
    pub config: wgpu::SurfaceConfiguration,
    pub dev_id: usize,
    transparent_alpha_mode: Option<wgpu::CompositeAlphaMode>,
    /// A composition swapchain keeps the alpha mode it was made with: a resize cannot change it.
    fixed_alpha: bool,
    /// `None` while trimmed; drawing creates them again.
    targets: Option<[wgpu::TextureView; 2]>,
    /// The real size while parked at 1x1.
    parked: Option<(u32, u32)>,
    pub blitter: TextureBlitter,
}

impl RenderSurface<'_> {
    pub fn target(&self, slot: usize) -> Option<&wgpu::TextureView> {
        self.targets.as_ref().map(|targets| &targets[slot])
    }

    pub fn ensure_targets(&mut self, device: &wgpu::Device) {
        if self.targets.is_none() {
            self.targets = Some(new_targets(device, self.config.width, self.config.height));
        }
    }

    pub fn drop_targets(&mut self) {
        self.targets = None;
    }

    pub fn parked(&self) -> Option<(u32, u32)> {
        self.parked
    }

    /// The composite alpha mode for a frame with or without a `<webview>` cutout.
    pub fn alpha_mode(&self, holes: bool) -> wgpu::CompositeAlphaMode {
        match self.transparent_alpha_mode {
            Some(mode) if holes || self.fixed_alpha => mode,
            _ => wgpu::CompositeAlphaMode::Auto,
        }
    }
}

impl Devices {
    pub fn new(instance: wgpu::Instance) -> Self {
        Self {
            instance,
            devices: Vec::new(),
        }
    }

    pub async fn create_surface(
        &mut self,
        source: &super::SurfaceSource,
        width: u32,
        height: u32,
    ) -> Result<RenderSurface<'static>, String> {
        // A surface made and dropped again can leave the window unusable for the CPU frames that
        // replace it.
        if let Some(drivers) = self.no_card_left(source).await {
            return Err(refused(&drivers));
        }
        let surface = source.create(&self.instance)?;
        let dev_id = self.device(Some(&surface)).await?;
        let bound = self.bind(source, surface, dev_id, width, height);
        if bound.is_err() {
            sentinel::released(&self.devices[dev_id].record());
        }
        bound
    }

    fn bind(
        &self,
        source: &super::SurfaceSource,
        surface: wgpu::Surface<'static>,
        dev_id: usize,
        width: u32,
        height: u32,
    ) -> Result<RenderSurface<'static>, String> {
        let handle = &self.devices[dev_id];
        super::texture_size(
            width,
            height,
            handle.device.limits().max_texture_dimension_2d,
        )?;
        let caps = surface.get_capabilities(&handle.adapter);
        let format = caps
            .formats
            .into_iter()
            .find(|f| {
                matches!(
                    f,
                    wgpu::TextureFormat::Rgba8Unorm | wgpu::TextureFormat::Bgra8Unorm
                )
            })
            .ok_or("VIEW_SURFACE: unsupported surface format")?;
        let transparent_alpha_mode = [
            wgpu::CompositeAlphaMode::PreMultiplied,
            wgpu::CompositeAlphaMode::PostMultiplied,
            wgpu::CompositeAlphaMode::Inherit,
        ]
        .into_iter()
        .find(|mode| caps.alpha_modes.contains(mode));
        let present_mode = if source.low_latency_present()
            && caps.present_modes.contains(&wgpu::PresentMode::Mailbox)
        {
            wgpu::PresentMode::Mailbox
        } else {
            wgpu::PresentMode::Fifo
        };
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width,
            height,
            present_mode,
            color_space: wgpu::SurfaceColorSpace::Auto,
            // With three buffers a HarmonyOS present at vsync waits for the compositor to free one.
            desired_maximum_frame_latency: if cfg!(target_env = "ohos") { 3 } else { 2 },
            alpha_mode: match transparent_alpha_mode {
                Some(mode) if source.fixed_alpha() || source.initial_transparent() => mode,
                _ => wgpu::CompositeAlphaMode::Auto,
            },
            view_formats: vec![],
        };
        configure(&surface, handle, &config)?;
        source.configured();
        Ok(RenderSurface {
            targets: None,
            parked: None,
            blitter: TextureBlitter::new(&handle.device, format),
            surface,
            config,
            dev_id,
            transparent_alpha_mode,
            fixed_alpha: source.fixed_alpha(),
        })
    }

    /// Switches `surface`'s composite alpha mode between opaque (`Auto`) and `transparent` only
    /// when a `<webview>` cutout enters or leaves the scene, so pages without `<webview>` stay
    /// opaque layers.
    pub fn set_surface_transparent(
        &self,
        surface: &mut RenderSurface<'_>,
        transparent: bool,
    ) -> Result<bool, String> {
        let desired = surface.alpha_mode(transparent);
        if surface.config.alpha_mode == desired {
            return Ok(false);
        }
        surface.config.alpha_mode = desired;
        configure(
            &surface.surface,
            &self.devices[surface.dev_id],
            &surface.config,
        )?;
        Ok(true)
    }

    pub fn resize_surface(
        &self,
        surface: &mut RenderSurface<'_>,
        width: u32,
        height: u32,
    ) -> Result<(), String> {
        let device = &self.devices[surface.dev_id].device;
        super::texture_size(width, height, device.limits().max_texture_dimension_2d)?;
        surface.config.width = width;
        surface.config.height = height;
        // Direct targets are allocated lazily only when a frame draws without `Compositor`,
        // avoiding two unused full-window texture allocations per resize step on composited pages.
        surface.targets = None;
        surface.parked = None;
        configure(
            &surface.surface,
            &self.devices[surface.dev_id],
            &surface.config,
        )
    }

    /// Configures a hidden surface at 1x1 until it draws again, freeing its full-size
    /// drawables while the host covers it.
    pub fn park_surface(&self, surface: &mut RenderSurface<'_>) -> Result<(), String> {
        if surface.parked.is_some() {
            return Ok(());
        }
        let size = (surface.config.width, surface.config.height);
        surface.config.width = 1;
        surface.config.height = 1;
        surface.parked = Some(size);
        configure(
            &surface.surface,
            &self.devices[surface.dev_id],
            &surface.config,
        )
    }

    pub fn unpark_surface(&self, surface: &mut RenderSurface<'_>) -> Result<(), String> {
        match surface.parked {
            Some((width, height)) => self.resize_surface(surface, width, height),
            None => Ok(()),
        }
    }

    /// The drivers the crash sentinel refuses for `source`, where they leave no graphics card
    /// that can draw into it.
    async fn no_card_left(&self, source: &super::SurfaceSource) -> Option<String> {
        let backends = source.backends();
        let fits = |d: &DeviceHandle| backends.contains(d.adapter.get_info().backend.into());
        if self.devices.iter().any(fits) {
            return None;
        }
        let adapters = self.instance.enumerate_adapters(backends).await;
        let (refused, left): (Vec<_>, Vec<_>) =
            adapters.iter().partition(|a| sentinel::blocked(&record(a)));
        if refused.is_empty() || left.iter().any(|a| !super::software(&a.get_info())) {
            return None;
        }
        let mut drivers: Vec<_> = refused.into_iter().map(record).collect();
        // Windows lists one card several times.
        drivers.dedup();
        Some(drivers.join(", "))
    }

    /// A device on probation whose adapter supports `compatible`, opened on first need.
    pub async fn device(
        &mut self,
        compatible: Option<&wgpu::Surface<'_>>,
    ) -> Result<usize, String> {
        let existing = match compatible {
            Some(surface) => self
                .devices
                .iter()
                .position(|d| d.adapter.is_surface_supported(surface)),
            None => (!self.devices.is_empty()).then_some(0),
        };
        if let Some(id) = existing {
            self.devices[id].loss.check()?;
            let driver = self.devices[id].record();
            return sentinel::arm(&driver)
                .then_some(id)
                .ok_or_else(|| refused(&driver));
        }
        let adapter = self.adapter(compatible).await?;
        let opened = self.open(adapter).await;
        // With no device the View draws on the CPU, so pages get no WebGPU adapter.
        if opened.is_none() {
            crate::webgpu::adapter::publish_cpu();
        }
        opened.ok_or_else(|| NO_DEVICE.into())
    }

    /// wgpu's choice, put on probation before anything opens it; the next graphics card that fits
    /// when the crash sentinel refuses its driver. Not a software adapter then: a page on one
    /// takes seconds per frame, the CPU renderer does not.
    async fn adapter(
        &self,
        compatible: Option<&wgpu::Surface<'_>>,
    ) -> Result<wgpu::Adapter, String> {
        let Ok(first) =
            wgpu::util::initialize_adapter_from_env_or_default(&self.instance, compatible).await
        else {
            crate::webgpu::adapter::publish_cpu();
            return Err(NO_DEVICE.into());
        };
        let driver = record(&first);
        if sentinel::arm(&driver) {
            return Ok(first);
        }
        let next = self
            .instance
            .enumerate_adapters(wgpu::Backends::all())
            .await
            .into_iter()
            .filter(|a| !super::software(&a.get_info()))
            .filter(|a| compatible.is_none_or(|surface| a.is_surface_supported(surface)))
            .find(|a| sentinel::arm(&record(a)));
        match next {
            Some(next) => {
                log::warn!(target: "lingxia_view", "refused {driver}: its driver is known to crash; drawing with {}", record(&next));
                Ok(next)
            }
            None => Err(refused(&driver)),
        }
    }

    /// Opens a device on `adapter`; None when it falls short of the renderer's limits.
    async fn open(&mut self, adapter: wgpu::Adapter) -> Option<usize> {
        let id = self.try_open(adapter.clone()).await;
        if id.is_none() {
            sentinel::released(&record(&adapter));
        }
        id
    }

    async fn try_open(&mut self, adapter: wgpu::Adapter) -> Option<usize> {
        let available = adapter.limits();
        let missing = shortfall(&available);
        if !missing.is_empty() {
            log::warn!(target: "lingxia_view", "GPU adapter {} falls short: {}", adapter.get_info().name, missing.join(", "));
            return None;
        }
        let required_limits = device_limits(available);
        #[cfg(any(
            target_os = "android",
            target_env = "ohos",
            windows,
            all(target_os = "macos", target_arch = "x86_64")
        ))]
        crate::renderer::glass_gate::judge(&adapter);
        let descriptor = wgpu::DeviceDescriptor {
            label: Some("LingXia UI"),
            // Timestamps measure sampled redraws; nothing depends on them.
            required_features: adapter.features()
                & (wgpu::Features::TIMESTAMP_QUERY
                    | wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS),
            required_limits,
            // Suballocated blocks stay while any resource in them lives, and growing blocks
            // (`MemoryUsage` reaches 64 MB) take full-window textures in: a page's freed
            // targets then never return to the system. At 8 MB those get blocks of their own.
            memory_hints: wgpu::MemoryHints::Manual {
                suballocated_device_memory_block_size: BLOCK..BLOCK,
            },
            ..Default::default()
        };
        #[cfg(any(target_os = "android", target_env = "ohos"))]
        let opened = video_device(&adapter, &descriptor);
        #[cfg(not(any(target_os = "android", target_env = "ohos")))]
        let opened = None;
        let (device, queue) = match opened {
            Some(opened) => opened,
            None => match adapter.request_device(&descriptor).await {
                Ok(opened) => opened,
                Err(error) => {
                    log::warn!(target: "lingxia_view", "GPU device on {} refused: {error}", adapter.get_info().name);
                    return None;
                }
            },
        };
        // wgpu may report loss synchronously inside submit, with renderer locks held.
        let loss = DeviceLoss::default();
        let signal = loss.clone();
        device.set_device_lost_callback(move |reason, _| signal.observe(reason));
        // Page WebGPU devices open on the adapter the UI device runs on.
        crate::webgpu::adapter::publish(&self.instance, &adapter);
        self.devices.push(DeviceHandle {
            loss,
            adapter,
            device,
            queue,
        });
        Some(self.devices.len() - 1)
    }
}

/// Suballocated memory block size, GPU-local; host-visible blocks are half.
const BLOCK: u64 = 8 << 20;

/// A Vulkan device that can import platform buffers (AHardwareBuffer, OH_NativeBuffer): video
/// frames, and WebGPU canvas slots on both the page and the UI device. wgpu leaves the extensions
/// off; `None` elsewhere or when the driver lacks them.
#[cfg(any(target_os = "android", target_env = "ohos"))]
pub(crate) fn video_device(
    adapter: &wgpu::Adapter,
    descriptor: &wgpu::DeviceDescriptor<'_>,
) -> Option<(wgpu::Device, wgpu::Queue)> {
    use ash::{ext, khr};
    #[cfg(target_os = "android")]
    let import = ash::android::external_memory_android_hardware_buffer::NAME;
    #[cfg(target_env = "ohos")]
    let import = crate::renderer::video::OHOS_EXTERNAL_MEMORY;
    let wanted = [
        import,
        ext::queue_family_foreign::NAME,
        khr::sampler_ycbcr_conversion::NAME,
        khr::external_memory::NAME,
        khr::dedicated_allocation::NAME,
        khr::get_memory_requirements2::NAME,
        khr::bind_memory2::NAME,
        khr::maintenance1::NAME,
    ];
    unsafe {
        let hal = adapter.as_hal::<wgpu::hal::api::Vulkan>()?;
        let capabilities = hal.physical_device_capabilities();
        if !capabilities.supports_extension(import) {
            return None;
        }
        let extra: Vec<&'static std::ffi::CStr> = wanted
            .into_iter()
            .filter(|name| capabilities.supports_extension(name))
            .collect();
        let opened = hal
            .open_with_callback(
                descriptor.required_features,
                &descriptor.required_limits,
                &descriptor.memory_hints,
                Some(Box::new(
                    move |args: wgpu::hal::vulkan::CreateDeviceCallbackArgs| {
                        for name in extra {
                            if !args.extensions.contains(&name) {
                                args.extensions.push(name);
                            }
                        }
                    },
                )),
            )
            .ok()?;
        drop(hal);
        adapter.create_device_from_hal(opened, descriptor).ok()
    }
}

/// Configures `surface`, reporting a failure instead of wgpu's default panic: a window that
/// still carries another surface refuses one while it rotates.
fn configure(
    surface: &wgpu::Surface<'_>,
    handle: &DeviceHandle,
    config: &wgpu::SurfaceConfiguration,
) -> Result<(), String> {
    handle.loss.check()?;
    let device = &handle.device;
    let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let oom = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
    surface.configure(device, config);
    let oom = pollster::block_on(oom.pop());
    let validation = pollster::block_on(validation.pop());
    configure_result(&handle.loss, oom.or(validation))?;
    // A covered window presents too, and its drawables may not come back: an acquire then
    // times out (refused, and the page holds) rather than blocking every page's render thread.
    #[cfg(target_vendor = "apple")]
    // SAFETY: only a layer property is set; the surface stays alive for the call.
    if let Some(hal) = unsafe { surface.as_hal::<wgpu::hal::api::Metal>() } {
        let layer = hal.render_layer().lock();
        let _: () = unsafe { objc2::msg_send![&**layer, setAllowsNextDrawableTimeout: true] };
    }
    Ok(())
}

fn configure_result(loss: &DeviceLoss, error: Option<wgpu::Error>) -> Result<(), String> {
    // wgpu-core loses the device on a swapchain OOM and also reports a scoped error.
    // Keep the cause in the log: frame recovery matches DEVICE_LOST exactly.
    if let Some(error @ wgpu::Error::OutOfMemory { .. }) = &error {
        log::warn!(target: "lingxia_view", "Surface::configure: {error}");
        loss.observe(wgpu::DeviceLostReason::Unknown);
    }
    // A driver reset can reach only the callback, with neither scope reporting it.
    loss.check()?;
    match error {
        None => Ok(()),
        Some(error) => Err(format!("{SURFACE_REFUSED}: {error}")),
    }
}

/// Prefix of the error for a window that refused its surface; binding again later may succeed.
pub const SURFACE_REFUSED: &str = "VIEW_SURFACE: the window refused a surface";

fn new_targets(device: &wgpu::Device, width: u32, height: u32) -> [wgpu::TextureView; 2] {
    [0; 2].map(|_| target_view(device, width, height))
}

pub(crate) const TARGET_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// The offscreen target: drawn by render passes, sampled by the blit and composition.
pub(crate) fn target_view(device: &wgpu::Device, width: u32, height: u32) -> wgpu::TextureView {
    super::create_texture(
        device,
        &wgpu::TextureDescriptor {
            label: Some("LingXia sparse target"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: TARGET_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        },
    )
    .create_view(&wgpu::TextureViewDescriptor::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swapchain_oom_invalidates_the_shared_device_even_before_the_callback() {
        let loss = DeviceLoss::default();
        let other = loss.clone();
        let oom = wgpu::Error::OutOfMemory {
            source: "swapchain allocation".into(),
        };
        let result = configure_result(&loss, Some(oom));
        assert_eq!(result, Err(super::super::DEVICE_LOST.into()));
        assert_eq!(other.check(), result);
    }

    #[test]
    fn a_surface_refusal_is_retryable_only_while_the_device_is_live() {
        let loss = DeviceLoss::default();
        let refused = || wgpu::Error::Validation {
            source: "window".into(),
            description: "Invalid surface".into(),
        };
        let error = configure_result(&loss, Some(refused())).unwrap_err();
        assert_eq!(error, format!("{SURFACE_REFUSED}: Invalid surface"));
        assert!(configure_result(&loss, None).is_ok());

        loss.observe(wgpu::DeviceLostReason::Unknown);
        for error in [None, Some(refused())] {
            assert_eq!(
                configure_result(&loss, error),
                Err(super::super::DEVICE_LOST.into())
            );
        }
    }

    #[test]
    fn large_displays_request_the_available_resolution() {
        for limit in [4096, u32::from(crate::viewport::MAX_SIDE), 16384] {
            let available = wgpu::Limits {
                max_texture_dimension_2d: limit,
                ..wgpu::Limits::default()
            };
            assert!(shortfall(&available).is_empty());
            assert_eq!(device_limits(available).max_texture_dimension_2d, limit);
        }
    }

    #[test]
    fn an_adapter_without_storage_buffers_meets_the_renderer_limits() {
        let downlevel = wgpu::Limits {
            max_storage_buffers_per_shader_stage: 0,
            max_texture_dimension_2d: 4096,
            max_texture_dimension_1d: 4096,
            ..wgpu::Limits::downlevel_webgl2_defaults()
        };
        assert!(shortfall(&downlevel).is_empty());
        let small = wgpu::Limits {
            max_texture_dimension_2d: 2048,
            ..downlevel
        };
        assert_eq!(
            shortfall(&small).len(),
            1,
            "a decoded image must fit on the device"
        );
    }
}
