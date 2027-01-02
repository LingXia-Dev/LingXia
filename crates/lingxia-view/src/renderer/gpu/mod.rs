pub(crate) mod blur;
pub mod color_filter;
pub mod composite;
mod device;
#[cfg(any(target_os = "android", target_env = "ohos"))]
pub(crate) use device::video_device;
mod encode;
#[cfg(any(target_env = "ohos", test))]
mod filtered_canvas;
pub use crate::hls;
pub(crate) mod images;
pub(crate) mod kawase;
pub mod liquid_glass;
pub(crate) mod pass;
pub(crate) mod scene;
pub(crate) mod surface;
pub(crate) mod text;
pub(crate) mod timing;
pub mod underlay;
pub use super::video;
pub(crate) mod video_quad;
mod zeroed;

pub use wgpu;

pub use device::SURFACE_REFUSED;
use device::{Devices, RenderSurface};
use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};
pub(crate) use zeroed::create_page_texture;
pub use zeroed::create_texture;

static SOFTWARE_ADAPTER: AtomicBool = AtomicBool::new(false);
static VIRTUAL_ADAPTER: AtomicBool = AtomicBool::new(false);

/// Whether the adapter draws in software. DXGI does not always flag WARP as such, and its Basic
/// Render Driver name identifies it on those machines too.
pub(crate) fn software(info: &wgpu::AdapterInfo) -> bool {
    matches!(info.device_type, wgpu::DeviceType::Cpu)
        || info.name.contains("Microsoft Basic Render Driver")
}

pub(crate) fn is_software_adapter() -> bool {
    SOFTWARE_ADAPTER.load(Ordering::Relaxed)
}

pub(crate) fn is_virtual_adapter() -> bool {
    VIRTUAL_ADAPTER.load(Ordering::Relaxed)
}

/// Device domain shared by related surfaces; page caches remain presenter-owned.
#[derive(Clone)]
pub struct Context(
    Arc<Mutex<Devices>>,
    Arc<Mutex<HashMap<usize, crate::renderer::gpu::pass::SceneRenderer>>>,
);

impl Default for Context {
    fn default() -> Self {
        Self::with_backends(wgpu::Backends::from_env().unwrap_or_default())
    }
}

impl Context {
    /// A device domain limited to `backends`.
    pub fn with_backends(backends: wgpu::Backends) -> Self {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends,
            // Debug builds would otherwise validate every call; `WGPU_DEBUG`/`WGPU_VALIDATION`
            // opt in.
            flags: wgpu::InstanceFlags::empty().with_env(),
            backend_options: wgpu::BackendOptions::from_env_or_default(),
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        Self(
            Arc::new(Mutex::new(Devices::new(instance))),
            Default::default(),
        )
    }

    pub(crate) fn lock(&self) -> Result<MutexGuard<'_, Devices>, String> {
        // A panic while binding a surface leaves the device list whole; the next bind starts over.
        Ok(self
            .0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()))
    }

    pub fn device_count(&self) -> Result<usize, String> {
        Ok(self.lock()?.devices.len())
    }

    /// Frees what was dropped: wgpu releases resources only at a maintain, and an idle page
    /// never submits one.
    pub fn reclaim(&self) {
        // Polled outside the context lock, which a wait would hold up.
        let devices: Vec<wgpu::Device> = match self.lock() {
            Ok(context) => context.devices.iter().map(|h| h.device.clone()).collect(),
            Err(_) => return,
        };
        for device in devices {
            let _ = device.poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: Some(std::time::Duration::from_millis(100)),
            });
        }
    }

    /// Only under the surface registry's exclusive GPU binding, never on page hide.
    pub(super) fn shrink_renderers(&self) {
        let renderers: Vec<_> = match self.1.lock() {
            Ok(registry) => registry.values().cloned().collect(),
            Err(_) => return,
        };
        for renderer in renderers {
            renderer.shrink();
        }
    }

    pub fn renderer_count(&self) -> Result<usize, String> {
        Ok(self
            .1
            .lock()
            .map_err(|_| "VIEW_SURFACE: poisoned renderer registry")?
            .len())
    }

    /// Opens the Vulkan device and builds its renderer before any surface exists, so the first
    /// page's draw does not compile every pipeline. False when there was nothing to warm.
    pub fn warm(&self) -> Result<bool, String> {
        // Without a sentinel a driver that crashes compiling would crash every launch.
        if !crate::renderer::sentinel::installed() || self.device_count()? > 0 {
            return Ok(false);
        }
        let mut devices = self.lock()?;
        let Ok(device_id) = pollster::block_on(devices.device(None)) else {
            return Ok(false);
        };
        let record = devices.devices[device_id].record();
        let device = devices.devices[device_id].device.clone();
        let queue = devices.devices[device_id].queue.clone();
        drop(devices);
        let warmed = self.renderer(device_id)?.warm(&device, &queue);
        // Compiling passed; the first surface arms the sentinel again for its draws.
        crate::renderer::sentinel::released(&record);
        warmed.map(|()| true)
    }

    pub(crate) fn renderer(
        &self,
        device_id: usize,
    ) -> Result<crate::renderer::gpu::pass::SceneRenderer, String> {
        let context = self.lock()?;
        if device_id >= context.devices.len() {
            return Err("VIEW_SURFACE: missing renderer device".into());
        }
        Ok(self
            .1
            .lock()
            .map_err(|_| "VIEW_SURFACE: poisoned renderer registry")?
            .entry(device_id)
            .or_insert_with(|| pass::SceneRenderer::new(context.devices[device_id].loss.clone()))
            .clone())
    }
}

pub(super) const DEVICE_LOST: &str = "VIEW_GPU_LOST: wgpu reported device loss";

/// The error when the crash sentinel leaves no graphics card: the page draws on the CPU.
pub const DRIVER_BLOCKED: &str = "VIEW_SURFACE: the graphics driver is known to crash";

/// One frame being drawn into a presenter's target slot, with the drawing state it borrowed.
pub(crate) struct PrepareJob {
    slot: usize,
    epoch: u64,
    revision: u64,
    composed: bool,
    keep_base: bool,
    width: u32,
    height: u32,
    device: wgpu::Device,
    queue: wgpu::Queue,
    target: Option<wgpu::TextureView>,
    depth: Option<wgpu::TextureView>,
    renderer: crate::renderer::gpu::pass::SceneRenderer,
    scenes: crate::renderer::gpu::scene::SceneCache,
    glyph_cache: glifo::GlyphPrepCache,
    images: crate::renderer::gpu::images::ImageTextures,
    compositor: Option<crate::renderer::gpu::composite::Compositor>,
    base: Option<(u64, wgpu::TextureView)>,
    /// What the target held before this frame, and what it holds after.
    held: Option<crate::renderer::gpu::scene::Drawn>,
    drawn: Option<crate::renderer::gpu::scene::Drawn>,
    /// What the slot holds drawn before this frame, and after it.
    list: Option<Held>,
    /// The slot's last composited output, which a composited frame draws over.
    recycled: Option<crate::renderer::gpu::composite::Surface>,
    /// Frames drawn since a video frame was imported, and whether this one imported one.
    quiet: u32,
    imported: bool,
    pass_us: Vec<[u64; 2]>,
    output: Option<crate::renderer::gpu::composite::Surface>,
    preparation_us: [u64; 4],
    scene_cache_hit: bool,
    /// Drawn for a capture: videos show the frame on screen and no player advances.
    capture: bool,
    /// Where it drew its videos, once it did, when all of them can be quads.
    placed: Option<Vec<video_quad::Placement>>,
}

/// Renders after which kept scenes are encoded again, under the atlas's 64-render entry age.
const ATLAS_REFRESH: u64 = 32;

/// Frames without a new video frame after which a video counts as still: a playing one keeps
/// drawing whole frames instead of re-rendering the kept base at its frame rate.
const VIDEO_QUIET_FRAMES: u32 = 3;

fn video_pending(fence: &Arc<()>, poll: impl FnOnce()) -> bool {
    // Each outstanding presentation owns a clone until its queue callback runs.
    if Arc::strong_count(fence) == 1 {
        return false;
    }
    poll();
    Arc::strong_count(fence) > 1
}

/// A frame keeps a base and may redraw only a box when no video draws or none has changed lately.
fn video_rests(has_video: bool, imported: bool, quiet: u32) -> bool {
    !has_video || (!imported && quiet.saturating_add(1) >= VIDEO_QUIET_FRAMES)
}

/// A new video frame changes pixels no slot record covers: every slot draws whole again.
fn settle_video(
    drawn: &mut [Option<crate::renderer::gpu::scene::Drawn>; 2],
    quiet: &mut u32,
    imported: bool,
) {
    if imported {
        *drawn = [None; 2];
        *quiet = 0;
    } else {
        *quiet = quiet.saturating_add(1);
    }
}

/// The commands that open and close the blurs vello could not draw with textures up to `limit`.
fn unfit_blurs(display: &crate::DisplayList, limit: u16) -> Result<Vec<usize>, String> {
    use crate::renderer::paint_common::{
        blur_filter, filter_layer, filter_viewport, layer_fits, scene_viewport,
    };
    use crate::scene::paint::{Paint, checked_paint_transform, transformed_clip};
    use kurbo::{Affine, Rect};
    use vello_common::filter::FilterData;
    struct Blur {
        at: usize,
        filter: FilterData,
        viewport: Rect,
        content: Option<Rect>,
    }
    let scale = Affine::scale(f64::from(display.scale));
    let scene = scene_viewport([display.width, display.height]);
    let mut transform = Affine::IDENTITY;
    // No layer passes the scene widened by every blur: where that fits, measure nothing.
    let mut widest = None;
    for paint in &display.commands {
        match paint {
            Paint::Transform(matrix) => transform = *matrix,
            Paint::Blur { radius, .. } => {
                let device = scale * checked_paint_transform(transform)?;
                let filter = FilterData::new(blur_filter(*radius), device);
                widest = Some(filter_viewport(&filter, widest.unwrap_or(scene)));
            }
            _ => {}
        }
    }
    let mut unfit = Vec::new();
    if widest.is_none_or(|widest| layer_fits(widest, limit)) {
        return Ok(unfit);
    }
    let rect = |[x, y, w, h]: [f32; 4]| {
        let [x, y, w, h] = [x, y, w, h].map(f64::from);
        Rect::new(x, y, x + w, y + h)
    };
    let everywhere = Rect::new(-1e7, -1e7, 1e7, 1e7);
    transform = Affine::IDENTITY;
    let mut clips: Vec<Rect> = Vec::new();
    let mut open: Vec<Blur> = Vec::new();
    for (at, paint) in display.commands.iter().enumerate() {
        let clip = clips.last().copied().unwrap_or(everywhere);
        let drawn = match paint {
            Paint::Transform(matrix) => {
                transform = checked_paint_transform(*matrix)?;
                continue;
            }
            Paint::Clip(shape) => {
                let shape = transformed_clip(*shape, transform)?.scaled(display.scale);
                clips.push(clip.intersect(rect(shape.extent())));
                continue;
            }
            Paint::PopClip => {
                clips.pop();
                continue;
            }
            Paint::Blur { radius, .. } => {
                let filter = FilterData::new(blur_filter(*radius), scale * transform);
                let parent = open.last().map_or(scene, |blur| blur.viewport);
                let viewport = filter_viewport(&filter, parent);
                open.push(Blur {
                    at,
                    filter,
                    viewport,
                    content: None,
                });
                continue;
            }
            Paint::PopBlur => {
                let blur = open.pop().ok_or("VIEW_SURFACE: mismatched blur")?;
                let Some(content) = blur.content else {
                    continue;
                };
                filter_layer(&blur.filter, content, blur.viewport, limit).unwrap_or_else(|| {
                    unfit.extend([blur.at, at]);
                    content
                })
            }
            Paint::Opacity { .. }
            | Paint::PopOpacity
            | Paint::Backdrop { .. }
            | Paint::PopBackdrop
            | Paint::Mask { .. } => continue,
            // A mask's fades fill its whole box.
            Paint::PopMask(mask) => (scale * mask.transform)
                .transform_rect_bbox(rect(mask.bounds))
                .intersect(clip),
            _ if open.is_empty() => continue,
            _ => match display.paint_box(paint, transform)? {
                // Antialiasing and hinted glyphs reach past the box.
                Some(Some(b)) => scale
                    .transform_rect_bbox(rect(b))
                    .inflate(2.0, 2.0)
                    .intersect(clip),
                Some(None) => continue,
                None => clip,
            },
        };
        if let Some(blur) = open.last_mut().filter(|_| !drawn.is_zero_area()) {
            blur.content = Some(blur.content.map_or(drawn, |held| held.union(drawn)));
        }
    }
    Ok(unfit)
}

fn direct_display(
    display: &crate::DisplayList,
    limit: u16,
) -> std::borrow::Cow<'_, crate::DisplayList> {
    use crate::scene::paint::Paint;
    let no_backdrop = display.requires_composition()
        && !crate::scene::composite::fits_frames(display.width, display.height, 2);
    // A list that cannot be measured fails as it is encoded, with its own error.
    let mut unfit = unfit_blurs(display, limit).unwrap_or_default();
    if unfit.is_empty() && !no_backdrop {
        return std::borrow::Cow::Borrowed(display);
    }
    let mut flat = display.clone();
    if no_backdrop {
        for paint in &mut flat.commands {
            if let Paint::Backdrop {
                glass: Some(material),
                ..
            } = paint
            {
                material.mode = crate::scene::glass::GlassTier::Solid;
                material.fallback_fill[3] = 1.0;
            }
        }
        crate::session::host::glass::flatten(&mut flat);
        // Flattening moved the commands.
        unfit = unfit_blurs(&flat, limit).unwrap_or_default();
    }
    // Preserve command indices for damage and animation spans when a layer cannot fit.
    let mut transform = kurbo::Affine::IDENTITY;
    for (at, paint) in flat.commands.iter_mut().enumerate() {
        match paint {
            Paint::Transform(matrix) => transform = *matrix,
            Paint::Blur { .. } | Paint::PopBlur if unfit.contains(&at) => {
                *paint = Paint::Transform(transform)
            }
            Paint::Backdrop { .. } | Paint::PopBackdrop if no_backdrop => {
                *paint = Paint::Transform(transform)
            }
            _ => {}
        }
    }
    std::borrow::Cow::Owned(flat)
}

impl PrepareJob {
    /// Draws `display`; holds no presenter or context lock.
    pub(crate) fn run(&mut self, display: &crate::DisplayList) -> Result<(), String> {
        #[cfg(target_env = "ohos")]
        filtered_canvas::begin_frame();
        let (width, height) = (self.width, self.height);
        let (has_video, imported) = if self.capture {
            (video::draws_video(display), false)
        } else {
            video::import_frames(&self.device, &self.queue, display)
        };
        self.imported = imported;
        let rests = video_rests(has_video, imported, self.quiet);
        if self.composed {
            let started = Instant::now();
            let compositor = self.compositor.get_or_insert_with(|| {
                crate::renderer::gpu::composite::Compositor::with_renderer(self.renderer.clone())
            });
            // Over the slot's last output, only the boxes that differ are drawn.
            let held = self.list.take();
            let recycled = self.recycled.take();
            // Only a frame drawn over its last output needs the list to diff the next against.
            let in_place = redraws_in_place(display, self.capture, true);
            self.list = in_place.then(|| Held {
                list: Arc::new(display.for_damage()),
                composed: true,
            });
            let mut unchanged = false;
            let kept = match (held, recycled) {
                (Some(held), Some(surface)) if held.composed && in_place => display
                    .damage(&held.list, false, false)
                    .map(|(boxes, same)| {
                        unchanged = same;
                        crate::renderer::gpu::composite::Kept {
                            surface,
                            boxes,
                            canvas: display.canvas,
                        }
                    }),
                _ => None,
            };
            self.output = Some(match kept {
                // A slot flattened under lease pressure may now recover.
                Some(kept) if unchanged && !kept.surface.refit => {
                    compositor.unchanged(kept.surface)
                }
                kept => compositor.render_display_over(display, &self.device, &self.queue, kept)?,
            });
            self.base = None;
            self.pass_us.clear();
            self.scenes.clear();
            self.images.clear();
            self.preparation_us = [0, 0, crate::renderer::micros(started), 0];
            self.scene_cache_hit = false;
            return Ok(());
        }
        if let Some(compositor) = &mut self.compositor {
            compositor.drew_direct();
        }

        let direct = direct_display(
            display,
            pass::filter_side(&self.device, display.width, display.height),
        );
        let display = direct.as_ref();
        let target = self.target.as_ref().ok_or("VIEW_SURFACE: no target")?;

        let size = vello_gpu::RenderSize {
            width: width as u16,
            height: height as u16,
        };
        let started = Instant::now();
        // A kept scene draws glyphs from the atlas, which drops those no render touched for 64
        // renders: well before that, every scene is encoded again.
        let renders = self.renderer.renders();
        let video_epoch = video::epoch();
        if has_video {
            self.placed = video_quad::placements(display);
        }
        let aged = renders.saturating_sub(self.scenes.encoded_at) > ATLAS_REFRESH;
        if self.scenes.video_epoch != video_epoch {
            self.scenes.clear();
        } else if aged {
            self.scenes.refresh();
        }
        if aged || self.scenes.video_epoch != video_epoch {
            self.scenes.encoded_at = renders;
            self.scenes.video_epoch = video_epoch;
        }
        // Over a target holding an earlier frame, only the boxes that differ are drawn.
        let held = self.list.take();
        let in_place = redraws_in_place(display, self.capture, false);
        self.list = in_place.then(|| Held {
            list: Arc::new(display.clone()),
            composed: false,
        });
        let boxes = held
            .filter(|held| !held.composed && in_place)
            .and_then(|held| display.damage_since(&held.list, false));
        if boxes.as_ref().is_some_and(Vec::is_empty) {
            self.drawn = None;
            self.pass_us.clear();
            self.preparation_us = [crate::renderer::micros(started), 0, 0, 0];
            self.scene_cache_hit = true;
            return Ok(());
        }
        let mut spare = None;
        let (scene_cache_hit, base, damage) = if let Some(boxes) = &boxes {
            let (scenes, prep) = (&mut self.scenes, &mut self.glyph_cache);
            self.renderer.with_resources(
                &self.device,
                &self.queue,
                width as u16,
                height as u16,
                |resources| {
                    scenes.prepare_boxes(
                        display,
                        &mut crate::renderer::gpu::text::Glyphs {
                            prep,
                            atlas: Some(resources),
                        },
                        boxes,
                    )
                },
            )??;
            self.drawn = None;
            (false, None, true)
        } else {
            let (scenes, prep) = (&mut self.scenes, &mut self.glyph_cache);
            let underlay = self.keep_base && rests;
            let scene_cache_hit = self.renderer.with_resources(
                &self.device,
                &self.queue,
                width as u16,
                height as u16,
                |resources| {
                    scenes.prepare_over(
                        display,
                        &mut crate::renderer::gpu::text::Glyphs {
                            prep,
                            atlas: Some(resources),
                        },
                        underlay,
                    )
                },
            )??;
            // A kept bottom segment is sampled by the pass above it, which clears the target. A
            // kept base would freeze a playing video drawn inside it.
            let base = self.scenes.base().filter(|_| self.keep_base && rests);
            // A base whose segment changed is drawn again into the same texture, not a new one.
            self.base = match self.base.take() {
                Some((id, view))
                    if view.texture().size() == target.texture().size() && base.is_some() =>
                {
                    if Some(id) == base {
                        Some((id, view))
                    } else {
                        spare = Some(view);
                        None
                    }
                }
                _ => None,
            };
            self.drawn = base.and(self.scenes.drawn());
            // Over a target holding this frame but for its moving parts, only their box is drawn.
            let damage = self.base.as_ref().and_then(|_| {
                crate::renderer::gpu::scene::damage(self.held, self.drawn, width, height)
            });
            if let Some(area) = damage {
                let (scenes, prep) = (&mut self.scenes, &mut self.glyph_cache);
                self.renderer.with_resources(
                    &self.device,
                    &self.queue,
                    width as u16,
                    height as u16,
                    |resources| {
                        scenes.prepare_damage(
                            display,
                            &mut crate::renderer::gpu::text::Glyphs {
                                prep,
                                atlas: Some(resources),
                            },
                            area,
                        )
                    },
                )??;
            }
            (scene_cache_hit, base, damage.is_some())
        };
        self.glyph_cache.maintain();
        let scene_us = crate::renderer::micros(started);
        let started = Instant::now();
        let pixels = display
            .bitmaps()
            .map(|bitmap| bitmap.pixels().clone())
            .chain(self.scenes.glyph_images().cloned());
        let mut bindings = self.images.bindings(&self.device, &self.queue, pixels)?;
        if has_video {
            video::bind(display, &self.device, &mut bindings);
        }
        let images_us = crate::renderer::micros(started);
        let [mut encode_us, mut submit_us] = [0, 0];
        self.pass_us.clear();
        let mut scenes = self.scenes.scenes();
        if let Some(id) = base {
            let first = if damage {
                None
            } else {
                Some(scenes.next().ok_or("VIEW_SURFACE: no base scene")?)
            };
            if let Some(first) = first.filter(|_| self.base.is_none()) {
                let view = spare.take().unwrap_or_else(|| {
                    crate::renderer::gpu::device::target_view(&self.device, width, height)
                });
                let [encode, submit] = self.renderer.draw(
                    &self.device,
                    &self.queue,
                    first,
                    &bindings,
                    crate::renderer::gpu::pass::Target {
                        size,
                        view: &view,
                        depth: self.depth.as_ref(),
                        init: vello_gpu::TargetInit::Clear(vello_gpu::ClearSettings::default()),
                    },
                )?;
                encode_us += encode;
                submit_us += submit;
                self.pass_us.push([encode, submit]);
                self.base = Some((id, view));
            }
            let base = &self.base.as_ref().ok_or("VIEW_SURFACE: no base")?.1;
            if base.texture() == target.texture() {
                return Err("VIEW_SURFACE: base is the render target".into());
            }
            bindings.insert(crate::renderer::gpu::scene::UNDERLAY, base.clone());
        }
        for (index, scene) in scenes.enumerate() {
            let first = index == 0;
            let [encode, submit] = self.renderer.draw(
                &self.device,
                &self.queue,
                scene,
                &bindings,
                crate::renderer::gpu::pass::Target {
                    size,
                    view: target,
                    depth: self.depth.as_ref(),
                    init: if first && !damage {
                        vello_gpu::TargetInit::Clear(vello_gpu::ClearSettings::default())
                    } else {
                        vello_gpu::TargetInit::SrcOver
                    },
                },
            )?;
            encode_us += encode;
            submit_us += submit;
            self.pass_us.push([encode, submit]);
        }
        self.preparation_us = [scene_us, images_us, encode_us, submit_us];
        self.scene_cache_hit = scene_cache_hit;
        Ok(())
    }
}

/// What a target slot holds drawn: a list, into the target or the slot's composited output.
#[derive(Clone)]
struct Held {
    list: Arc<crate::DisplayList>,
    composed: bool,
}

/// Whether a frame may draw only what changed over the frame its slot holds: not for a
/// capture, while something animates on the direct path (the kept base redraws that), or
/// for a frame whose pixels the page's opaque background does not start from, which a box
/// cannot clear. A `<webview>` hole is such a frame: it opens when the view gets ready, with
/// no change to the list for damage to see.
fn redraws_in_place(display: &crate::DisplayList, capture: bool, composed: bool) -> bool {
    !capture
        && (composed || display.animated.is_empty())
        && !display.composites_with_alpha()
        && display
            .composition_span(0..display.commands.len() + 1)
            .is_ok_and(|(background, _)| background)
}

/// The target slot for `revision`: one drawn again keeps its slot; else the older (or no)
/// revision's, as the newer may still wait to present. Frames thus alternate slots, and a slot
/// holds the frame before last.
fn slot_for(prepared: [Option<u64>; 2], revision: u64) -> usize {
    match prepared {
        _ if prepared[0] == Some(revision) => 0,
        _ if prepared[1] == Some(revision) => 1,
        [None, _] => 0,
        [_, None] => 1,
        [Some(a), Some(b)] => usize::from(b < a),
    }
}

/// A page that loads again numbers its frames from the start: `revision` is then below every
/// revision held, which frames of one page, prepared in order, never are.
fn restarted(prepared: [Option<u64>; 2], revision: u64) -> bool {
    let mut held = prepared.iter().flatten().peekable();
    held.peek().is_some() && held.all(|held| revision < *held)
}

/// The slot a capture reads: what is on screen, else the newest frame prepared.
fn shown_slot(prepared: [Option<u64>; 2], presented: Option<u64>) -> Option<usize> {
    presented
        .and_then(|shown| prepared.iter().position(|held| *held == Some(shown)))
        .or_else(|| {
            (0..2)
                .filter(|slot| prepared[*slot].is_some())
                .max_by_key(|slot| prepared[*slot])
        })
}

/// What [`Presenter::capture`] leaves to do.
pub enum Capture {
    /// Read already: width, height and straight-alpha RGBA rows, or none held.
    Pixels(Option<(u32, u32, Vec<u8>)>),
    /// To draw off screen at the device's pixels, with the presenter released.
    Offscreen(Box<Offscreen>),
}

/// A kept frame to draw again at the device's pixels.
pub struct Offscreen {
    job: PrepareJob,
    display: crate::DisplayList,
}

impl Offscreen {
    /// Width, height and straight-alpha RGBA rows.
    pub fn draw(mut self) -> Result<(u32, u32, Vec<u8>), String> {
        self.job.run(&self.display)?;
        let texture = match &self.job.output {
            Some(output) => output.texture(),
            None => self
                .job
                .target
                .as_ref()
                .ok_or("VIEW_SURFACE: no target")?
                .texture(),
        };
        Ok((
            self.job.width,
            self.job.height,
            read_texture(&self.job.device, &self.job.queue, texture)?,
        ))
    }
}
/// Surface ownership and presentation stay on the platform UI thread.
pub struct Presenter {
    surface: Option<RenderSurface<'static>>,
    device_id: usize,
    /// The revision each target holds, until a newer preparation reuses it.
    prepared: [Option<u64>; 2],
    presentation_us: [u64; 4],
    preparation_us: [u64; 4],
    /// Encode and submit time of each scene pass in the last direct preparation.
    pass_us: Vec<[u64; 2]>,
    /// The bottom static segment rendered once while the rest of the page animates.
    base: Option<(u64, wgpu::TextureView)>,
    /// False from a release until the next present: frames prepared meanwhile (a hidden
    /// page's in-flight ones) must not keep a new base.
    keep_base: bool,
    scene_cache_hit: bool,
    /// Bumped when the surface goes away or is bound anew: a frame drawn across it is dropped.
    epoch: u64,
    renderer: crate::renderer::gpu::pass::SceneRenderer,
    scenes: crate::renderer::gpu::scene::SceneCache,
    glyph_cache: glifo::GlyphPrepCache,
    images: crate::renderer::gpu::images::ImageTextures,
    compositor: Option<crate::renderer::gpu::composite::Compositor>,
    composed: [Option<crate::renderer::gpu::composite::Surface>; 2],
    /// What each target slot holds, so a frame can redraw only what moved since.
    drawn: [Option<crate::renderer::gpu::scene::Drawn>; 2],
    /// The display list each target slot holds drawn, so a frame redraws only what changed.
    lists: [Option<Held>; 2],
    quiet: u32,

    depth: Option<wgpu::TextureView>,
    context: Context,
    /// This presenter's adapter record for the crash sentinel.
    adapter: String,
    backend: &'static str,
    /// The window, bound again on resume.
    target: Option<SurfaceSource>,
    /// The newest drawn frame while it draws video, which a new video frame redraws, or while
    /// it rasterizes off the device's scale, which a capture draws again at the device's.
    retained: Option<(u64, Box<crate::DisplayList>)>,
    /// The revision last shown.
    presented: Option<u64>,
    /// How many frames were shown, video's redraws of one revision among them.
    frames_shown: u64,
    /// The newest revision completed while presents were held; readback prefers it over an
    /// earlier `presented` slot without triggering video rebinds.
    held_revision: Option<u64>,
    /// When the page last drew a frame of its own; its frames carry new video frames too.
    page_drawn: Option<Instant>,
    video_fence: Option<Arc<()>>,
    /// How the kept frame's videos redraw as quads, for the revision it was built for.
    video_plan: Option<video_quad::Plan>,
    /// Where the last frame drawn whole has its videos: quads redraw no other place.
    placed: Option<Vec<video_quad::Placement>>,
    /// Built off the render thread on first need: compiling them would stall a frame.
    video_pipelines: Arc<std::sync::OnceLock<video_quad::Pipelines>>,
    video_pipelines_started: bool,
    /// The last frame prepared drew its videos as quads over the frame before.
    drew_quads: bool,
}

#[cfg(target_vendor = "apple")]
struct AutoreleasePool(*mut std::ffi::c_void);

#[cfg(target_vendor = "apple")]
impl Drop for AutoreleasePool {
    fn drop(&mut self) {
        unsafe { objc_autoreleasePoolPop(self.0) };
    }
}

/// Commits this thread's layer changes and drains its autorelease pool on drop, actions off:
/// on a thread with no run loop an implicit transaction or undrained pool keeps every layer and
/// drawable it touched.
#[must_use]
pub struct LayerTransaction {
    #[cfg(target_vendor = "apple")]
    _pool: AutoreleasePool,
}

#[cfg(target_vendor = "apple")]
unsafe extern "C" {
    fn objc_autoreleasePoolPush() -> *mut std::ffi::c_void;
    fn objc_autoreleasePoolPop(pool: *mut std::ffi::c_void);
}

impl LayerTransaction {
    pub fn begin() -> Self {
        #[cfg(target_vendor = "apple")]
        {
            let _pool = AutoreleasePool(unsafe { objc_autoreleasePoolPush() });
            unsafe {
                let class = objc2::class!(CATransaction);
                let _: () = objc2::msg_send![class, begin];
                let _: () = objc2::msg_send![class, setDisableActions: true];
            }
            Self { _pool }
        }
        #[cfg(not(target_vendor = "apple"))]
        {
            Self {}
        }
    }
}

impl Drop for LayerTransaction {
    fn drop(&mut self) {
        // The flush also commits an implicit transaction this thread opened outside one of ours,
        // which an explicit commit nested inside it would not. `_pool` drops right after.
        #[cfg(target_vendor = "apple")]
        unsafe {
            let class = objc2::class!(CATransaction);
            let _: () = objc2::msg_send![class, commit];
            let _: () = objc2::msg_send![class, flush];
        }
    }
}

/// What a presenter binds its wgpu surface to.
#[derive(Clone)]
pub enum SurfaceSource {
    Window {
        target: Arc<dyn Fn() -> wgpu::SurfaceTarget<'static> + Send + Sync>,
        transparent: bool,
    },
    /// A CAMetalLayer taken from its view on the main thread: wgpu binds a view only there,
    /// a layer from any thread.
    #[cfg(target_vendor = "apple")]
    Layer(Arc<dyn MetalLayer>),
    /// A DirectComposition visual: wgpu makes a composition swapchain its content.
    #[cfg(windows)]
    Visual(Arc<dyn CompositionVisual>),
}

/// Owns a DirectComposition visual for as long as it lives.
///
/// # Safety
/// `visual` returns a live `IDCompositionVisual` that stays valid while `self` lives.
#[cfg(windows)]
pub unsafe trait CompositionVisual: Send + Sync {
    /// The `IDCompositionVisual`.
    fn visual(&self) -> std::ptr::NonNull<std::ffi::c_void>;
    /// The visual took a new swapchain, which shows only once its device commits.
    fn commit(&self);
    /// A frame of `width`×`height` was just presented to the visual's swapchain.
    fn presented(&self, width: u32, height: u32) {
        let _ = (width, height);
        self.commit();
    }
    /// The swapchain was suspended or detached from the visual.
    fn reset(&self) {}
}

/// Refuses a surface no page can draw: empty, or past the largest texture side.
fn surface_size(width: u32, height: u32) -> Result<(), String> {
    crate::viewport::dimensions("VIEW_SURFACE", width, height)
}

fn texture_size(width: u32, height: u32, limit: u32) -> Result<(), String> {
    surface_size(width, height)?;
    crate::viewport::within("VIEW_SURFACE: device texture", width, height, limit)
}

/// Keeps a CAMetalLayer retained for as long as it lives.
///
/// # Safety
/// `layer` returns a live `CAMetalLayer` that stays retained while `self` lives.
#[cfg(target_vendor = "apple")]
pub unsafe trait MetalLayer: Send + Sync {
    fn layer(&self) -> std::ptr::NonNull<std::ffi::c_void>;
}

impl SurfaceSource {
    pub fn window<W>(window: Arc<W>) -> Self
    where
        Arc<W>: Into<wgpu::SurfaceTarget<'static>>,
        W: Send + Sync + 'static,
    {
        Self::Window {
            target: Arc::new(move || window.clone().into()),
            transparent: false,
        }
    }

    /// Configures the initial swapchain for transparent composition so see-through surfaces
    /// (such as window overlays) do not destroy and recreate their swapchain on the first frame.
    pub fn with_transparent(self, transparent: bool) -> Self {
        match self {
            Self::Window { target, .. } => Self::Window {
                target,
                transparent,
            },
            #[allow(unreachable_patterns)]
            other => other,
        }
    }

    pub(crate) fn initial_transparent(&self) -> bool {
        matches!(
            self,
            Self::Window {
                transparent: true,
                ..
            }
        )
    }

    /// The backends that can draw into it.
    fn backends(&self) -> wgpu::Backends {
        match self {
            #[cfg(windows)]
            Self::Visual(_) => wgpu::Backends::DX12,
            _ => wgpu::Backends::all(),
        }
    }

    fn create(&self, instance: &wgpu::Instance) -> Result<wgpu::Surface<'static>, String> {
        match self {
            Self::Window { target, .. } => instance.create_surface(target()),
            // SAFETY: `MetalLayer` keeps the layer alive with the source; the surface retains it too.
            #[cfg(target_vendor = "apple")]
            Self::Layer(layer) => unsafe {
                instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::CoreAnimationLayer(
                    layer.layer().as_ptr(),
                ))
            },
            // SAFETY: `CompositionVisual` keeps the visual alive with the source; the surface retains it too.
            #[cfg(windows)]
            Self::Visual(visual) => unsafe {
                instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::CompositionVisual(
                    visual.visual().as_ptr(),
                ))
            },
        }
        .map_err(|e| e.to_string())
    }

    /// A composition swapchain is made transparent where `<webview>` cutouts show through:
    /// it cannot switch alpha modes later.
    pub(crate) fn fixed_alpha(&self) -> bool {
        #[cfg(windows)]
        {
            matches!(self, Self::Visual(_))
        }
        #[cfg(not(windows))]
        {
            false
        }
    }

    /// DirectComposition visuals already pace frames on `DwmFlush`; `Mailbox` (`Present(0, 0)`)
    /// commits the newest buffer for the upcoming DWM pass without a second flip-queue frame.
    pub(crate) fn low_latency_present(&self) -> bool {
        #[cfg(windows)]
        {
            matches!(self, Self::Visual(_))
        }
        #[cfg(not(windows))]
        {
            false
        }
    }

    pub(crate) fn configured(&self) {
        #[cfg(windows)]
        if let Self::Visual(visual) = self {
            visual.commit();
        }
    }

    pub(crate) fn presented(&self, width: u32, height: u32) {
        #[cfg(windows)]
        if let Self::Visual(visual) = self {
            visual.presented(width, height);
        }
        #[cfg(not(windows))]
        let _ = (width, height);
    }

    pub(crate) fn reset(&self) {
        #[cfg(windows)]
        if let Self::Visual(visual) = self {
            visual.reset();
        }
    }
}

impl Presenter {
    pub fn context(&self) -> Context {
        self.context.clone()
    }

    /// The renderer label for frame metrics, from the adapter this presenter actually uses.
    pub fn backend(&self) -> &'static str {
        self.backend
    }

    /// The adapter record: backend, ids, driver and renderer release.
    pub fn adapter(&self) -> &str {
        &self.adapter
    }

    /// The window and size this presenter draws to while bound; `None` while suspended.
    pub fn binding(&self) -> Option<(SurfaceSource, u32, u32)> {
        let surface = self.surface.as_ref()?;
        Some((
            self.target.clone()?,
            surface.config.width,
            surface.config.height,
        ))
    }

    pub fn new(source: SurfaceSource, width: u32, height: u32) -> Result<Self, String> {
        Self::with_context(Context::default(), source, width, height)
    }

    /// On `context`'s adapter, or [`DRIVER_BLOCKED`] when the crash sentinel leaves no graphics
    /// card that fits and the page draws on the CPU.
    pub fn with_fallback(
        context: Context,
        source: SurfaceSource,
        width: u32,
        height: u32,
    ) -> Result<Self, String> {
        let mut presenter = Self::with_context(context, source.clone(), width, height)?;
        presenter.target = Some(source);
        Ok(presenter)
    }

    pub fn with_context(
        context: Context,
        source: SurfaceSource,
        width: u32,
        height: u32,
    ) -> Result<Self, String> {
        surface_size(width, height)?;
        let mut shared = context.lock()?;
        let surface = pollster::block_on(shared.create_surface(&source, width, height))?;
        let info = shared.devices[surface.dev_id].adapter().get_info();
        let software = software(&info);
        if software {
            SOFTWARE_ADAPTER.store(true, Ordering::Relaxed);
        }
        // A macOS guest draws on the "Apple Paravirtual device".
        if info.name.contains("Paravirtual") {
            VIRTUAL_ADAPTER.store(true, Ordering::Relaxed);
        }
        let adapter = adapter_record(&info);
        let backend = match info.backend {
            wgpu::Backend::Vulkan => "vello-vulkan",
            wgpu::Backend::Metal => "vello-metal",
            wgpu::Backend::Dx12 => "vello-dx12",
            _ => "vello-gpu",
        };
        let device_id = surface.dev_id;
        drop(shared);
        let renderer = context.renderer(device_id).inspect_err(|_| {
            crate::renderer::sentinel::released(&adapter);
        })?;
        Ok(Self {
            surface: Some(surface),
            device_id,
            prepared: [None; 2],
            presentation_us: [0; 4],
            preparation_us: [0; 4],
            pass_us: Vec::new(),
            base: None,
            keep_base: true,
            epoch: 0,
            scene_cache_hit: false,
            renderer,
            scenes: Default::default(),
            images: Default::default(),
            compositor: None,
            composed: [None, None],
            drawn: [None; 2],
            lists: Default::default(),
            quiet: VIDEO_QUIET_FRAMES,
            glyph_cache: Default::default(),
            depth: None,
            context,
            adapter,
            backend,
            target: None,
            retained: None,
            presented: None,
            frames_shown: 0,
            held_revision: None,
            page_drawn: None,
            video_fence: software.then(|| Arc::new(())),
            video_plan: None,
            placed: None,
            video_pipelines: Default::default(),
            video_pipelines_started: false,
            drew_quads: false,
        })
    }

    /// A presenter with no surface, for capture tests.
    #[cfg(test)]
    fn headless(context: Context) -> Result<Self, String> {
        let device_id = pollster::block_on(context.lock()?.device(None))?;
        let renderer = context.renderer(device_id)?;
        Ok(Self {
            surface: None,
            device_id,
            prepared: [None; 2],
            presentation_us: [0; 4],
            preparation_us: [0; 4],
            pass_us: Vec::new(),
            base: None,
            keep_base: true,
            epoch: 0,
            scene_cache_hit: false,
            renderer,
            scenes: Default::default(),
            images: Default::default(),
            compositor: None,
            composed: [None, None],
            drawn: [None; 2],
            lists: Default::default(),
            quiet: VIDEO_QUIET_FRAMES,
            glyph_cache: Default::default(),
            depth: None,
            context,
            adapter: String::new(),
            backend: "vello-gpu",
            target: None,
            retained: None,
            presented: None,
            frames_shown: 0,
            held_revision: None,
            page_drawn: None,
            video_fence: None,
            video_plan: None,
            placed: None,
            video_pipelines: Default::default(),
            video_pipelines_started: false,
            drew_quads: false,
        })
    }

    pub fn suspend(&mut self) {
        self.epoch += 1;
        if let Some(target) = &self.target {
            target.reset();
        }
        self.retained = None;
        self.presented = None;
        self.held_revision = None;
        self.surface = None;
        // The source owns the native window too. Release it after the swapchain.
        self.target = None;
        self.depth = None;
        self.images.clear();
        self.composed = [None, None];
        self.base = None;
        self.prepared = [None; 2];
        self.drawn = [None; 2];
        self.lists = Default::default();
        self.video_plan = None;
        self.placed = None;
        if let Some(compositor) = &mut self.compositor {
            compositor.clear();
        }
        self.scenes.clear();
        self.scene_cache_hit = false;
    }

    /// Bind to `window` again, e.g. after its `Surface` was recreated.
    pub fn resume(&mut self, source: SurfaceSource, width: u32, height: u32) -> Result<(), String> {
        surface_size(width, height)?;
        // A window carries one surface at a time; release the old one, and everything drawn
        // for it, before binding anew.
        self.suspend();
        let mut context = self.context.lock()?;
        let surface = pollster::block_on(context.create_surface(&source, width, height))?;
        if surface.dev_id != self.device_id {
            return Err("VIEW_SURFACE: device changed".into());
        }
        self.target = Some(source);
        self.surface = Some(surface);
        Ok(())
    }

    pub fn prepare(
        &mut self,
        display: &crate::DisplayList,
        width: u32,
        height: u32,
        revision: u64,
    ) -> Result<bool, String> {
        if !self.needs_configure(width, height, display.composites_with_alpha())
            && self.redraw_frames(revision, display)?
        {
            return Ok(true);
        }
        self.prepare_inner(
            display,
            width,
            height,
            revision,
            display.requires_composition(),
        )
    }

    /// Execute shared group composition and retain its output through presentation.
    pub fn prepare_composited(
        &mut self,
        display: &crate::DisplayList,
        width: u32,
        height: u32,
        revision: u64,
    ) -> Result<bool, String> {
        self.prepare_inner(display, width, height, revision, true)
    }

    fn prepare_inner(
        &mut self,
        display: &crate::DisplayList,
        width: u32,
        height: u32,
        revision: u64,
        composed: bool,
    ) -> Result<bool, String> {
        let Some(mut job) = self.begin_prepare(display, width, height, revision, composed)? else {
            return Ok(false);
        };
        let result = job.run(display);
        self.finish_prepare(job, result)
    }

    /// Whether `begin_prepare` needs to call `surface.configure()` (unpark, resize, or alpha toggle).
    pub(crate) fn needs_configure(&self, width: u32, height: u32, transparent: bool) -> bool {
        if surface_size(width, height).is_err() {
            return false;
        }
        let Some(surface) = &self.surface else {
            return false;
        };
        surface.parked() == Some((width, height))
            || surface.config.width != width
            || surface.config.height != height
            || surface.config.alpha_mode != surface.alpha_mode(transparent)
    }

    /// Runs surface configuration (`unpark_surface`, `resize_surface`,
    /// `set_surface_transparent`). Callers sharing a device must hold `GPU.write()`.
    pub(crate) fn configure_for_prepare(
        &mut self,
        width: u32,
        height: u32,
        transparent: bool,
    ) -> Result<(), String> {
        if width == 0 || height == 0 {
            return Ok(());
        }
        surface_size(width, height)?;
        self.renderer.loss.check()?;
        if let Some(surface) = &mut self.surface
            && surface.parked() == Some((width, height))
        {
            self.context.lock()?.unpark_surface(surface)?;
        }
        let Some(surface) = &mut self.surface else {
            return Ok(());
        };
        let context = self.context.lock()?;
        if surface.config.width != width || surface.config.height != height {
            surface.config.alpha_mode = surface.alpha_mode(transparent);
            context.resize_surface(surface, width, height)?;
            if let Some(target) = &self.target {
                target.configured();
            }
            drop(context);
            self.resized();
        } else {
            context.set_surface_transparent(surface, transparent)?;
        }
        Ok(())
    }

    /// Picks the target slot and lends the drawing state to a [`PrepareJob`], which draws
    /// without this presenter: presenting the other slot does not wait for it.
    pub(crate) fn begin_prepare(
        &mut self,
        display: &crate::DisplayList,
        width: u32,
        height: u32,
        revision: u64,
        composed: bool,
    ) -> Result<Option<PrepareJob>, String> {
        if width == 0 || height == 0 {
            return Ok(None);
        }
        surface_size(width, height)?;
        if u32::from(display.width) != width || u32::from(display.height) != height {
            return Err("VIEW_SURFACE: display dimensions mismatch".into());
        }
        self.configure_for_prepare(width, height, display.composites_with_alpha())?;
        let Some(surface) = &mut self.surface else {
            return Ok(None);
        };
        let context = self.context.lock()?;
        // The frames held belong to the page as it was before it loaded again: kept, the
        // higher one would look newest for good and every new frame would share one slot.
        if restarted(self.prepared, revision) {
            self.prepared = [None; 2];
            self.drawn = [None; 2];
            self.lists = Default::default();
            self.composed = [None, None];
            self.presented = None;
            self.held_revision = None;
            self.retained = None;
            self.video_plan = None;
            self.placed = None;
        }
        let slot = slot_for(self.prepared, revision);
        let device = &context.devices[surface.dev_id];
        // The next frame must leave the presented slot intact even when two leases cannot fit.
        let composed =
            composed && crate::scene::composite::fits_frames(display.width, display.height, 2);
        let (target, depth) = if composed {
            (None, None)
        } else {
            if self.depth.is_none() {
                self.depth = Some(depth_view(surface, &device.device));
            }
            surface.ensure_targets(&device.device);
            (
                Some(
                    surface
                        .target(slot)
                        .ok_or("VIEW_SURFACE: no target")?
                        .clone(),
                ),
                self.depth.clone(),
            )
        };
        self.prepared[slot] = None;
        // The slot's previous output was presented: this frame draws over it or frees it.
        let recycled = self.composed[slot].take();
        Ok(Some(PrepareJob {
            slot,
            epoch: self.epoch,
            revision,
            composed,
            keep_base: self.keep_base,
            width,
            height,
            device: device.device.clone(),
            queue: device.queue.clone(),
            target,
            depth,
            renderer: self.renderer.clone(),
            scenes: std::mem::take(&mut self.scenes),
            glyph_cache: std::mem::take(&mut self.glyph_cache),
            images: std::mem::take(&mut self.images),
            compositor: self.compositor.take(),
            base: self.base.take(),
            held: self.drawn[slot].take(),
            drawn: None,
            list: self.lists[slot].take(),
            recycled,
            quiet: self.quiet,
            imported: false,
            pass_us: std::mem::take(&mut self.pass_us),
            output: None,
            preparation_us: [0; 4],
            scene_cache_hit: false,
            capture: false,
            placed: None,
        }))
    }

    /// Takes the drawing state back; the frame is ready to present unless the surface was
    /// suspended or rebound while it drew.
    pub(crate) fn finish_prepare(
        &mut self,
        job: PrepareJob,
        result: Result<(), String>,
    ) -> Result<bool, String> {
        self.scenes = job.scenes;
        self.glyph_cache = job.glyph_cache;
        self.images = job.images;
        self.compositor = job.compositor;
        self.base = job.base;
        self.pass_us = job.pass_us;
        if job.epoch != self.epoch {
            // Drawn for a surface that is gone: drop what it would have kept.
            self.images.clear();
            self.base = None;
            if let Some(compositor) = &mut self.compositor {
                compositor.clear();
            }
            self.scenes.clear();
            return result.map(|()| false);
        }
        settle_video(&mut self.drawn, &mut self.quiet, job.imported);
        result?;
        self.composed[job.slot] = job.output;
        self.preparation_us = job.preparation_us;
        self.scene_cache_hit = job.scene_cache_hit;
        self.prepared[job.slot] = Some(job.revision);
        self.drew_quads = false;
        // A whole draw replaces the layers even when the revision is unchanged.
        self.video_plan = None;
        self.placed = job.placed;
        self.drawn[job.slot] = job.drawn;
        self.lists[job.slot] = job.list;
        Ok(true)
    }

    /// Whether the last frame prepared drew only its videos, as quads over the frame before.
    pub fn drew_quads(&self) -> bool {
        self.drew_quads
    }

    /// Whether the newest frame prepared went through the compositor.
    fn drew_composed(&self) -> bool {
        shown_slot(self.prepared, None).is_some_and(|slot| self.composed[slot].is_some())
    }

    /// The newest frame's passes: its scene draws when composited, else their CPU times.
    pub fn passes(&self) -> serde_json::Value {
        match &self.compositor {
            Some(compositor) if self.drew_composed() => serde_json::json!(compositor.draws()),
            _ => serde_json::json!(self.pass_us),
        }
    }

    /// The newest frame's compositor work, `None` when it drew without composition.
    pub fn composite_stats(&self) -> Option<crate::renderer::gpu::composite::CompositeStats> {
        self.compositor
            .as_ref()
            .filter(|_| self.drew_composed())
            .map(|compositor| compositor.stats())
    }

    /// Backdrops captured and filtered so far, and the filtered images held for later frames:
    /// `(filtered, cached, cached_bytes)`.
    pub fn backdrop_cache_stats(&self) -> (u64, usize, u64) {
        self.compositor.as_ref().map_or((0, 0, 0), |compositor| {
            let (cached, bytes) = compositor.cached_backdrops();
            (compositor.backdrop_filters(), cached, bytes)
        })
    }

    /// CPU wall time for acquire, encode, submit, and present; these are not GPU timestamps.
    pub fn presentation_timings_us(&self) -> [u64; 4] {
        self.presentation_us
    }

    /// CPU wall time for scene construction, texture handling, encoding and submission.
    /// Multipass composition reports its combined time in the encoding slot.
    pub fn preparation_timings_us(&self) -> [u64; 4] {
        self.preparation_us
    }

    /// Hidden but kept: drop the render targets a redraw rebuilds. The surface keeps showing
    /// the last frame, and scene and image caches stay for the next one.
    pub fn trim(&mut self) {
        self.trim_with(false);
    }

    /// [`Self::trim`] for a host that covers the surface with its own snapshot of the last
    /// frame: the surface parks on every backend, since nothing reads what it still shows.
    pub fn trim_covered(&mut self) {
        self.trim_with(true);
    }

    fn trim_with(&mut self, park: bool) {
        self.base = None;
        self.depth = None;
        if let Some(surface) = &mut self.surface {
            surface.drop_targets();
            if park
                && let Ok(context) = self.context.lock()
                && let Err(error) = context.park_surface(surface)
            {
                log::warn!(target: "lingxia_view", "GPU surface park failed: {error}");
            }
        }
        self.composed = [None, None];
        self.prepared = [None; 2];
        self.drawn = [None; 2];
        self.lists = Default::default();
        self.video_plan = None;
        self.placed = None;
        if let Some(compositor) = &mut self.compositor {
            compositor.clear();
        }
    }

    /// Memory pressure: drop what the next frame can render again.
    pub fn release_transient(&mut self) {
        self.base = None;
        self.keep_base = false;
        // The target remains valid, so keep its geometry for rebuilding the plan.
        self.video_plan = None;
        if let Some(compositor) = &mut self.compositor {
            compositor.release_transient();
        }
    }

    /// Bytes of composition textures (layers and backdrops), leased and idle; depth excluded.
    pub fn composite_bytes(&self) -> u64 {
        self.compositor
            .as_ref()
            .map_or(0, |compositor| compositor.texture_stats().bytes)
    }

    /// Bytes held only to speed up coming frames.
    pub fn transient_bytes(&self) -> u64 {
        self.base.as_ref().map_or(0, |(_, view)| {
            let size = view.texture().size();
            u64::from(size.width) * u64::from(size.height) * 4
        })
    }

    pub fn scene_cache_hit(&self) -> bool {
        self.scene_cache_hit
    }

    /// Keeps `display` as drawn for `revision` while it draws video, rasterizes off the
    /// device's scale or shows a `<webview>` (a capture draws it again with the pictures);
    /// true when it draws video.
    pub(crate) fn retain(&mut self, revision: u64, display: Box<crate::DisplayList>) -> bool {
        self.page_drawn = Some(Instant::now());
        let video = self.surface.is_some() && video::draws_video(&display);
        let keep = video
            || (self.surface.is_some() && display.device_raster().is_some())
            || display.draws_webview();
        self.retained = keep.then_some((revision, display));
        // The quad pipelines compile while the first video frames decode.
        if video {
            self.warm_video_pipelines(device::TARGET_FORMAT);
        }
        video
    }

    fn warm_video_pipelines(&mut self, format: wgpu::TextureFormat) {
        if self.video_pipelines_started {
            return;
        }
        let Ok((device, _)) = self.device_queue() else {
            return;
        };
        self.video_pipelines_started = true;
        let cell = self.video_pipelines.clone();
        let _ = std::thread::Builder::new()
            .name("lingxia-video-pipelines".into())
            .spawn(move || {
                let _ = cell.set(video_quad::Pipelines::new(&device, format));
            });
    }

    /// The kept frame, once shown and a player in it has a newer frame: it is lent out to be
    /// drawn again and given back with [`Self::restore`].
    pub(crate) fn take_due(&mut self) -> Option<(u64, Box<crate::DisplayList>)> {
        let (revision, display) = self.retained.as_ref()?;
        if self.presented != Some(*revision) {
            return None;
        }
        // While the page draws frames of its own (a scroll), each carries the newest video
        // frame: a redraw between them would only add GPU work.
        // A player's first frame never waits: the page drew it as blank.
        if self
            .page_drawn
            .is_some_and(|drawn| drawn.elapsed() < std::time::Duration::from_millis(25))
            && !video::awaits_first(display)
        {
            return None;
        }
        if !video::has_new(display) {
            return None;
        }
        // Skip only refreshes of the retained display. The next tick imports the
        // newest frames, and polling drives callbacks even if no page submits.
        if let Some(fence) = &self.video_fence
            && video_pending(fence, || {
                if let Ok((device, _)) = self.device_queue() {
                    let _ = device.poll(wgpu::PollType::Poll);
                }
            })
        {
            return None;
        }
        self.retained.take()
    }

    /// The kept frame, when it is the one [`Self::readback`] answers with: lent out as by
    /// [`Self::take_due`].
    pub(crate) fn take_read(&mut self) -> Option<(u64, Box<crate::DisplayList>)> {
        let (revision, _) = self.retained.as_ref()?;
        if self.held_revision.or(self.presented) != Some(*revision) {
            return None;
        }
        self.retained.take()
    }

    pub(crate) fn device_queue(&self) -> Result<(wgpu::Device, wgpu::Queue), String> {
        let context = self.context.lock()?;
        let device = &context.devices[self.device_id];
        device.loss.check()?;
        Ok((device.device.clone(), device.queue.clone()))
    }

    /// Draws the new frames of `display`'s videos into the target holding `revision` as quads,
    /// with no vello render once the revision's plan exists: `Some(false)` when no player had a
    /// new frame, `None` when this frame cannot be redrawn this way and needs a whole redraw.
    pub(crate) fn redraw_video(
        &mut self,
        revision: u64,
        display: &crate::DisplayList,
        damage: &[[u16; 4]],
    ) -> Result<Option<bool>, String> {
        let Some(slot) = self
            .prepared
            .iter()
            .position(|held| *held == Some(revision))
        else {
            return Ok(None);
        };
        if self.composed[slot].is_some() || display.requires_composition() {
            return Ok(None);
        }
        let Some(surface) = &self.surface else {
            return Ok(None);
        };
        let Some(target) = surface.target(slot).cloned() else {
            return Ok(None);
        };
        let (device, queue) = self.device_queue()?;
        // The target does not hold a blur that gave way.
        let side = pass::filter_side(&device, display.width, display.height);
        if !unfit_blurs(display, side).is_ok_and(|unfit| unfit.is_empty()) {
            return Ok(None);
        }
        let format = target.texture().format();
        let Some(pipelines) = self.video_pipelines.get().filter(|p| p.format() == format) else {
            self.warm_video_pipelines(format);
            return Ok(None);
        };
        let started = Instant::now();
        let (_, imported) = video::import_frames(&device, &queue, display);
        let import_us = crate::renderer::micros(started);
        let started = Instant::now();
        let plan = self.video_plan.as_ref();
        let serves = plan.is_some_and(|plan| plan.serves(revision, slot));
        // Boxes that changed besides the players' frames go into the plan's layers.
        if let Some(plan) = plan.filter(|_| serves && !damage.is_empty()) {
            let mut draw = video_quad::Draw {
                device: &device,
                queue: &queue,
                renderer: &mut self.renderer,
                glyph_cache: &mut self.glyph_cache,
                images: &mut self.images,
                page_glyphs: self.scenes.glyph_images().cloned().collect(),
            };
            if !video_quad::update(&mut draw, plan, display, damage)? {
                return Ok(None);
            }
        }
        if !serves {
            self.video_plan = None;
            let Some(placed) = &self.placed else {
                return Ok(None);
            };
            let page_glyphs = self.scenes.glyph_images().cloned().collect();
            let mut draw = video_quad::Draw {
                device: &device,
                queue: &queue,
                renderer: &mut self.renderer,
                glyph_cache: &mut self.glyph_cache,
                images: &mut self.images,
                page_glyphs,
            };
            self.video_plan = video_quad::plan(
                &mut draw, pipelines, display, placed, damage, revision, slot,
            )?;
            if self.video_plan.is_some() {
                video::note_plan(crate::renderer::micros(started));
            }
        }
        let plan_us = crate::renderer::micros(started);
        let Some(plan) = &self.video_plan else {
            return Ok(None);
        };
        if !imported && damage.is_empty() {
            return Ok(Some(false));
        }
        settle_video(&mut self.drawn, &mut self.quiet, true);
        let started = Instant::now();
        if !video_quad::redraw(plan, pipelines, &device, &queue, &target) {
            return Ok(None);
        }
        self.preparation_us = [plan_us, import_us, crate::renderer::micros(started), 0];
        Ok(Some(true))
    }

    /// Draws `revision` as quads over the newest frame, with what else changed drawn into the
    /// quads' layers: a page drawing every refresh (a game's canvas) under a changing HUD then
    /// costs no whole vello render. False, with nothing changed, when it cannot: a player moved,
    /// a change reaches outside the players, or the frame needs composition.
    pub(crate) fn redraw_frames(
        &mut self,
        revision: u64,
        display: &crate::DisplayList,
    ) -> Result<bool, String> {
        let Some((kept, previous)) = &self.retained else {
            return Ok(false);
        };
        let kept = *kept;
        if !display.animated.is_empty() {
            return Ok(false);
        }
        let Some(damage) = display.damage_but_frames(previous) else {
            return Ok(false);
        };
        let Some(from) = self.prepared.iter().position(|held| *held == Some(kept)) else {
            return Ok(false);
        };
        // A frame still waiting to present keeps its target: a copy of it is drawn over.
        let slot = if self.presented == Some(kept) {
            from
        } else {
            1 - from
        };
        if slot != from && !self.copy_target(from, slot)? {
            return Ok(false);
        }
        let replaced = self.prepared[slot].replace(revision);
        if let Some(plan) = &mut self.video_plan {
            plan.relabel(kept, revision, slot);
        }
        self.preparation_us = [0; 4];
        self.scene_cache_hit = false;
        let drawn = self.redraw_video(revision, display, &damage);
        if matches!(drawn, Ok(Some(_))) {
            self.drew_quads = true;
            self.pass_us.clear();
            if slot != from {
                self.lists[slot] = self.lists[from].clone();
                self.drawn[slot] = None;
            }
            // The slot now shows `display` where it changed: a later draw diffs against it.
            if !damage.is_empty() {
                if let Some(held) = &mut self.lists[slot] {
                    held.list = Arc::new(display.clone());
                }
                self.drawn[slot] = None;
            }
        } else {
            // The copy replaced what the slot held.
            self.prepared[slot] = if slot == from { replaced } else { None };
            if slot != from {
                self.lists[slot] = None;
                self.drawn[slot] = None;
            }
            if let Some(plan) = &mut self.video_plan {
                plan.relabel(revision, kept, from);
            }
        }
        drawn.map(|drawn| drawn.is_some())
    }

    /// Copies target slot `from` into slot `to`; false when either holds a composited frame.
    fn copy_target(&self, from: usize, to: usize) -> Result<bool, String> {
        if self.composed[from].is_some() || self.composed[to].is_some() {
            return Ok(false);
        }
        let Some(surface) = &self.surface else {
            return Ok(false);
        };
        let (Some(source), Some(target)) = (surface.target(from), surface.target(to)) else {
            return Ok(false);
        };
        let (device, queue) = self.device_queue()?;
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("LingXia frame copy"),
        });
        encoder.copy_texture_to_texture(
            source.texture().as_image_copy(),
            target.texture().as_image_copy(),
            source.texture().size(),
        );
        queue.submit([encoder.finish()]);
        Ok(true)
    }

    /// Gives a lent frame back, unless a newer one was kept meanwhile.
    pub(crate) fn restore(&mut self, revision: u64, display: Box<crate::DisplayList>) {
        if self.retained.is_none() && self.surface.is_some() {
            self.retained = Some((revision, display));
        }
    }

    pub fn present(&mut self, revision: u64) -> Result<bool, String> {
        match self.try_present(revision)? {
            PresentOutcome::Presented => Ok(true),
            PresentOutcome::Refused => Ok(false),
            PresentOutcome::Outdated(width, height) => {
                self.reconfigure_outdated(width, height)?;
                Ok(false)
            }
        }
    }

    /// Reconfigures an outdated swapchain after [`Self::try_present`] returns
    /// [`PresentOutcome::Outdated`]. Callers sharing a device must hold `GPU.write()`.
    pub(crate) fn reconfigure_outdated(&mut self, width: u32, height: u32) -> Result<(), String> {
        let Some(surface) = &mut self.surface else {
            return Ok(());
        };
        if surface.config.width != width || surface.config.height != height {
            return Ok(());
        }
        let context = self.context.lock()?;
        context.resize_surface(surface, width, height)?;
        if let Some(target) = &self.target {
            target.configured();
        }
        drop(context);
        self.resized();
        Ok(())
    }

    fn resized(&mut self) {
        self.depth = None;
        // The resize allocated blank targets: nothing held is drawn in them any more.
        self.prepared = [None; 2];
        self.drawn = [None; 2];
        self.lists = Default::default();
        self.video_plan = None;
        self.placed = None;
        self.composed = [None, None];
    }

    pub(crate) fn try_present(&mut self, revision: u64) -> Result<PresentOutcome, String> {
        self.renderer.loss.check()?;
        self.presentation_us = [0; 4];
        let Some(slot) = self
            .prepared
            .iter()
            .position(|held| *held == Some(revision))
        else {
            log::debug!(target: "lingxia_view", "gpu present refused: revision {revision} is no longer held");
            return Ok(PresentOutcome::Refused);
        };
        let Some(surface) = &mut self.surface else {
            log::debug!(target: "lingxia_view", "gpu present refused: no surface");
            return Ok(PresentOutcome::Refused);
        };
        let (device, queue) = {
            let context = self.context.lock()?;
            let device = &context.devices[surface.dev_id];
            (device.device.clone(), device.queue.clone())
        };
        let width = surface.config.width;
        let height = surface.config.height;
        let started = Instant::now();
        let texture = match surface.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(texture)
            | wgpu::CurrentSurfaceTexture::Suboptimal(texture) => texture,
            wgpu::CurrentSurfaceTexture::Outdated => {
                log::debug!(target: "lingxia_view", "gpu present refused: surface outdated, resized to {width}x{height}");
                return Ok(PresentOutcome::Outdated(width, height));
            }
            wgpu::CurrentSurfaceTexture::Timeout => {
                log::debug!(target: "lingxia_view", "gpu present refused: surface acquire timed out");
                return Ok(PresentOutcome::Refused);
            }
            wgpu::CurrentSurfaceTexture::Occluded => {
                log::debug!(target: "lingxia_view", "gpu present refused: surface occluded");
                return Ok(PresentOutcome::Refused);
            }
            other => return Err(format!("VIEW_SURFACE: {other:?}")),
        };
        self.presentation_us[0] = started.elapsed().as_micros() as u64;
        let started = Instant::now();
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("LingXia UI present"),
        });
        let view = texture
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let span = timing::begin(&mut encoder);
        surface.blitter.copy(
            &device,
            &mut encoder,
            match &self.composed[slot] {
                Some(output) => output.view(),
                None => surface.target(slot).ok_or("VIEW_SURFACE: no target")?,
            },
            &view,
        );
        timing::end(&mut encoder, span);
        let command = encoder.finish();
        self.presentation_us[1] = started.elapsed().as_micros() as u64;
        let started = Instant::now();
        queue.submit([command]);
        self.renderer.loss.check()?;
        self.presentation_us[2] = started.elapsed().as_micros() as u64;
        let started = Instant::now();
        queue.present(texture);
        self.renderer.loss.check()?;
        if let Some(target) = &self.target {
            target.presented(width, height);
        }
        self.presentation_us[3] = started.elapsed().as_micros() as u64;
        crate::renderer::sentinel::presented(&self.adapter);
        self.keep_base = true;
        self.presented = Some(revision);
        self.frames_shown += 1;
        self.held_revision = None;
        if let Some((_, display)) = &self.retained {
            video::presented(display);
            if let Some(fence) = &self.video_fence
                && video::draws_video(display)
            {
                let pending = Arc::clone(fence);
                queue.on_submitted_work_done(move || drop(pending));
            }
        }
        Ok(PresentOutcome::Presented)
    }

    /// The newest frame at the device's pixels: read from the target holding it, or, when the
    /// surface shows it at another scale, a copy to draw again off screen once this presenter
    /// is released, so the capture does not hold back the surface's next frame.
    pub fn capture(&mut self) -> Result<Capture, String> {
        // A `<webview>` shows through a hole the target holds no pixels for: such a frame is
        // drawn again with each web view's picture in its place.
        let Some((revision, display)) = self
            .retained
            .as_ref()
            .filter(|(_, display)| display.device_raster().is_some() || display.draws_webview())
        else {
            return self.readback().map(Capture::Pixels);
        };
        let mut display = (**display).clone();
        if display.device_raster().is_some() {
            display.swap_raster();
        }
        display.web_pictures = true;
        let job = self.offscreen(*revision, &display)?;
        Ok(Capture::Offscreen(Box::new(Offscreen { job, display })))
    }

    /// Draws `display` whole into a target of its own.
    #[cfg(test)]
    fn draw_offscreen(
        &mut self,
        revision: u64,
        display: &crate::DisplayList,
    ) -> Result<(u32, u32, Vec<u8>), String> {
        Offscreen {
            job: self.offscreen(revision, display)?,
            display: display.clone(),
        }
        .draw()
    }

    /// A job drawing `display` into a target of its own, sharing only the renderer and its
    /// atlas with the surface's frames.
    fn offscreen(
        &mut self,
        revision: u64,
        display: &crate::DisplayList,
    ) -> Result<PrepareJob, String> {
        let (width, height) = (u32::from(display.width), u32::from(display.height));
        let (device, queue) = self.device_queue()?;
        texture_size(width, height, device.limits().max_texture_dimension_2d)?;
        let composed = display.requires_composition()
            && crate::scene::composite::fits_frames(display.width, display.height, 2);
        let (target, depth) = if composed {
            (None, None)
        } else {
            (
                Some(device::target_view(&device, width, height)),
                Some(crate::renderer::gpu::pass::depth_texture_view(
                    &device,
                    &vello_gpu::RenderSize {
                        width: width as u16,
                        height: height as u16,
                    },
                )),
            )
        };
        Ok(PrepareJob {
            slot: 0,
            epoch: self.epoch,
            revision,
            composed,
            keep_base: false,
            width,
            height,
            target,
            device: device.clone(),
            queue: queue.clone(),
            depth,
            renderer: self.renderer.clone(),
            scenes: Default::default(),
            glyph_cache: Default::default(),
            images: Default::default(),
            compositor: None,
            base: None,
            held: None,
            drawn: None,
            list: None,
            recycled: None,
            quiet: 0,
            imported: false,
            pass_us: Vec::new(),
            output: None,
            preparation_us: [0; 4],
            scene_cache_hit: false,
            capture: true,
            placed: None,
        })
    }

    /// Marks `revision` as the newest completed frame while presents are held, so `readback`
    /// returns it instead of an earlier presented slot. Its draw may still be queued.
    pub fn mark_held(&mut self, revision: u64) {
        self.held_revision = Some(revision);
    }

    pub(crate) fn device(&self) -> Option<wgpu::Device> {
        let surface = self.surface.as_ref()?;
        let context = self.context.lock().ok()?;
        Some(context.devices[surface.dev_id].device.clone())
    }

    /// The frame on screen, for glass drawn over it on the same `device`; `id` names this
    /// presenter.
    pub(crate) fn underlay(&self, id: u64, device: &wgpu::Device) -> Option<underlay::Underlay> {
        if self.device()? != *device {
            return None;
        }
        let slot = shown_slot(self.prepared, self.presented)?;
        self.prepared[slot]?;
        let (view, lease) = match &self.composed[slot] {
            Some(output) => (output.view().clone(), Some(output.clone())),
            None => (self.surface.as_ref()?.target(slot)?.clone(), None),
        };
        Some(underlay::Underlay::new(view, lease, id, self.frames_shown))
    }

    /// The newest frame this presenter holds, shown or waiting to be, as straight-alpha RGBA rows.
    pub fn readback(&self) -> Result<Option<(u32, u32, Vec<u8>)>, String> {
        let Some(surface) = &self.surface else {
            return Ok(None);
        };
        let Some(slot) = shown_slot(self.prepared, self.held_revision.or(self.presented)) else {
            return Ok(None);
        };
        let texture = match &self.composed[slot] {
            Some(output) => output.texture(),
            None => match surface.target(slot) {
                Some(target) => target.texture(),
                None => return Ok(None),
            },
        };
        let (device, queue) = {
            let context = self.context.lock()?;
            let device = &context.devices[surface.dev_id];
            (device.device.clone(), device.queue.clone())
        };
        let pixels = read_texture(&device, &queue, texture)?;
        let size = texture.size();
        Ok(Some((size.width, size.height, pixels)))
    }
}

pub(crate) enum PresentOutcome {
    Presented,
    Refused,
    /// Swapchain is outdated; caller must call `Presenter::reconfigure_outdated` under `GPU.write()`.
    Outdated(u32, u32),
}

/// Copy an RGBA8 texture to the CPU: rows packed, premultiplied alpha undone.
fn read_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    texture: &wgpu::Texture,
) -> Result<Vec<u8>, String> {
    let size = texture.size();
    let row = size.width * 4;
    let stride =
        row.div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT) * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let bytes = u64::from(stride) * u64::from(size.height);
    let limit = device.limits().max_buffer_size;
    if bytes > limit {
        return Err(format!(
            "VIEW_SURFACE: {}x{} readback needs {bytes} bytes, device limit {limit}",
            size.width, size.height
        ));
    }
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("LingXia UI readback"),
        size: bytes,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(stride),
                rows_per_image: Some(size.height),
            },
        },
        size,
    );
    queue.submit([encoder.finish()]);
    let (send, receive) = std::sync::mpsc::channel();
    buffer
        .slice(..)
        .map_async(wgpu::MapMode::Read, move |result| {
            let _ = send.send(result);
        });
    // WARP can take many seconds to finish a readback under load; a real GPU
    // returns in milliseconds.
    let timeout = std::time::Duration::from_secs(if is_software_adapter() { 30 } else { 5 });
    device
        .poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: Some(timeout),
        })
        .map_err(|e| format!("VIEW_SURFACE: readback: {e}"))?;
    receive
        .recv_timeout(timeout)
        .map_err(|e| format!("VIEW_SURFACE: readback: {e}"))?
        .map_err(|e| format!("VIEW_SURFACE: readback: {e}"))?;
    let mapped = buffer
        .slice(..)
        .get_mapped_range()
        .map_err(|e| format!("VIEW_SURFACE: readback: {e}"))?;
    let mut pixels = Vec::with_capacity((row * size.height) as usize);
    for line in mapped.chunks(stride as usize) {
        pixels.extend_from_slice(&line[..row as usize]);
    }
    drop(mapped);
    buffer.unmap();
    for pixel in pixels.as_chunks_mut::<4>().0 {
        let alpha = u16::from(pixel[3]);
        if alpha != 0 && alpha != 255 {
            for channel in &mut pixel[..3] {
                *channel = ((u16::from(*channel) * 255 + alpha / 2) / alpha).min(255) as u8;
            }
        }
    }
    Ok(pixels)
}

/// The crash sentinel's record of an adapter: backend, ids, driver and renderer release, so an
/// update to any of them is tried again.
#[doc(hidden)]
pub fn adapter_record(info: &wgpu::AdapterInfo) -> String {
    let record = format!(
        "{:?}|{:04x}:{:04x}|{}|{}|{}|lingxia-view {}",
        info.backend,
        info.vendor,
        info.device,
        info.name,
        info.driver,
        info.driver_info,
        env!("CARGO_PKG_VERSION")
    );
    #[cfg(target_os = "android")]
    if super::sentinel::is_maleoon_910(&record) && maleoon::has_workarounds() {
        // All three compiler and Vulkan layout workarounds must be linked to enter probation.
        return format!("{record}|lod0+bflags+flatac");
    }
    #[cfg(target_env = "ohos")]
    if super::sentinel::is_harmony_maleoon(&record) && maleoon::omits_empty_binding_flags() {
        return format!("{record}|bflags");
    }
    record
}

#[cfg(any(
    target_os = "android",
    target_env = "ohos",
    all(test, not(any(target_vendor = "apple", target_arch = "wasm32")))
))]
mod maleoon;

/// The renderer's depth buffer for `surface`'s size.
fn depth_view(surface: &RenderSurface<'_>, device: &wgpu::Device) -> wgpu::TextureView {
    crate::renderer::gpu::pass::depth_texture_view(
        device,
        &vello_gpu::RenderSize {
            width: surface.config.width as u16,
            height: surface.config.height as u16,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wide_blur(width: u16, blur: u16) -> crate::DisplayList {
        let module = crate::session::tests::source(&format!(
            "function render(){{return h('view',{{style:{{width:'100%',height:48,backgroundColor:'#ff0000',filter:'blur({blur}px)'}}}})}}",
        ));
        crate::ViewSession::new(&module)
            .unwrap()
            .layout(width, 64, 1.0)
            .unwrap()
    }

    #[test]
    fn large_displays_leave_room_for_filter_padding() {
        let width = crate::viewport::MAX_SIDE;
        // Three deviations a side in whole tiles, and vello's border.
        for (blur, room) in [(2, 2 * 8 + 12), (20, 2 * 60 + 12)] {
            let display = wide_blur(width, blur);
            let padded = direct_display(&display, width + room);
            assert!(matches!(padded, std::borrow::Cow::Borrowed(_)));
            let flat = direct_display(&display, width + room - 1);
            assert!(!flat.has_blur(&flat.commands));
            assert_eq!(flat.commands.len(), display.commands.len());
            assert_eq!(flat.width, width);
        }
    }

    #[test]
    fn only_the_blurs_that_cannot_fit_give_way() {
        use crate::scene::paint::Paint;
        let width = crate::viewport::MAX_SIDE;
        let blur = |node, radius| Paint::Blur { node, radius };
        let rect = |w| Paint::Rect {
            bounds: [0.0, 0.0, w, 48.0],
            color: [255, 0, 0, 255],
            radius: 0.0,
            corners: None,
        };
        let mut display = wide_blur(width, 2);
        display.animated.clear();
        let kept = |display: &crate::DisplayList, limit| -> Vec<usize> {
            let direct = direct_display(display, limit);
            let blurs = direct.commands.iter().filter_map(|paint| match paint {
                Paint::Blur { node, .. } => Some(*node),
                _ => None,
            });
            blurs.collect()
        };
        let full = f32::from(width);
        display.commands = vec![
            blur(1, 20.0),
            rect(100.0),
            Paint::PopBlur,
            blur(2, 20.0),
            rect(full),
            Paint::PopBlur,
        ];
        assert_eq!(kept(&display, width), [1]);
        // The outer blur is the larger: it alone gives way.
        display.commands = vec![
            blur(1, 20.0),
            blur(2, 2.0),
            rect(full),
            Paint::PopBlur,
            Paint::PopBlur,
        ];
        let outer = width + 2 * 60 + 12;
        assert_eq!(kept(&display, outer), [1, 2]);
        assert_eq!(kept(&display, outer - 1), [2]);
        // A clip cuts what the blur reads.
        display.commands = vec![
            Paint::Clip(crate::scene::node::ClipSnapshot {
                bounds: [0.0, 0.0, 100.0, 48.0],
                radius: 0.0,
                radii: None,
                transform: None,
            }),
            blur(1, 20.0),
            rect(full),
            Paint::PopBlur,
            Paint::PopClip,
        ];
        assert_eq!(kept(&display, width), [1]);
    }

    #[test]
    fn a_blur_off_the_tile_grid_takes_one_tile_more() {
        use crate::scene::paint::Paint;
        let mut display = wide_blur(8192, 2);
        let mut unfit = |x, limit| {
            display.commands = vec![
                Paint::Clip(crate::scene::node::ClipSnapshot {
                    bounds: [x, 0.0, 8164.0, 48.0],
                    radius: 0.0,
                    radii: None,
                    transform: None,
                }),
                Paint::Blur {
                    node: 1,
                    radius: 2.0,
                },
                Paint::Rect {
                    bounds: [0.0, 0.0, 8192.0, 48.0],
                    color: [255, 0, 0, 255],
                    radius: 0.0,
                    corners: None,
                },
                Paint::PopBlur,
                Paint::PopClip,
            ];
            unfit_blurs(&display, limit).unwrap()
        };
        assert!(unfit(4.0, 8192).is_empty());
        // As a video at x = 1 records it.
        assert_eq!(unfit(3.0, 8192), [1, 3]);
        assert!(unfit(3.0, 8196).is_empty());
        // The page's measure foresees that with a tile held back.
        assert_eq!(unfit(4.0, 8192 - 4), [1, 3]);
    }

    #[test]
    fn a_page_with_room_for_all_its_blurs_is_not_measured() {
        use crate::scene::paint::Paint;
        let mut display = wide_blur(4096, 2);
        let blur = |radius| Paint::Blur { node: 1, radius };
        let rect = Paint::Rect {
            bounds: [0.0, 0.0, 4096.0, 48.0],
            color: [255, 0, 0, 255],
            radius: 0.0,
            corners: None,
        };
        // Measuring these fails: one blur closes twice.
        display.commands = vec![blur(2.0), rect.clone(), Paint::PopBlur, Paint::PopBlur];
        let room = 4096 + 2 * 8 + 12;
        assert!(unfit_blurs(&display, room).unwrap().is_empty());
        assert!(unfit_blurs(&display, room - 1).is_err());
        // No radius slips past the check.
        display.commands = vec![blur(1e6), rect, Paint::PopBlur];
        assert_eq!(unfit_blurs(&display, u16::MAX).unwrap(), [0, 2]);
    }

    #[test]
    fn a_direct_frame_reports_no_earlier_compositor_work() {
        let mut presenter = Presenter::headless(Context::default()).expect("GPU adapter required");
        let display = crate::session::tests::large_display(256, 256);
        let mut job = presenter.offscreen(0, &display).unwrap();
        job.run(&display).unwrap();
        presenter.compositor = job.compositor.take();
        presenter.composed[0] = job.output.take();
        presenter.prepared = [Some(0), None];
        assert!(presenter.composite_stats().is_some());
        assert!(presenter.passes()[0].is_object());
        presenter.prepared[1] = Some(1);
        presenter.pass_us = vec![[1, 2]];
        assert!(presenter.composite_stats().is_none());
        assert_eq!(presenter.passes(), serde_json::json!([[1, 2]]));
    }

    #[test]
    fn large_displays_preserve_content_when_only_one_root_fits() {
        let side = crate::viewport::MAX_SIDE;
        let display = crate::session::tests::large_display(side, side);
        let direct = direct_display(&display, side);
        assert!(!direct.requires_composition());
        assert_eq!(direct.commands.len(), display.commands.len());
        assert_eq!(direct.cost().glyphs, display.cost().glyphs);
        assert_eq!(direct.loaded_image_count(), 1);
    }

    #[test]
    fn large_displays_check_the_device_before_allocating() {
        assert!(texture_size(5120, 2880, 8192).is_ok());
        assert!(texture_size(7680, 4320, 8192).is_ok());
        let error = texture_size(5120, 2880, 4096).unwrap_err();
        assert!(error.contains("5120x2880") && error.contains("4096"));
        let error = texture_size(1, 8193, 16384).unwrap_err();
        assert!(error.contains("1x8193") && error.contains("8192"));
    }

    #[test]
    #[ignore = "requires a GPU with large textures"]
    fn large_displays_keep_group_pixels_across_three_frames() {
        use crate::scene::paint::Paint;
        let mut presenter = Presenter::headless(Context::default()).unwrap();
        for (w, h) in [(5120, 2880), (6016, 3384)] {
            for depth in [1, 2] {
                let mut display = crate::session::tests::large_display(w, h);
                // A tiny backdrop inside forces the opacity groups onto the compositor.
                let mut paints = vec![
                    Paint::Opacity {
                        node: 0,
                        alpha: 0.5
                    };
                    depth
                ];
                let rect = |bounds, color| Paint::Rect {
                    bounds,
                    color,
                    radius: 0.0,
                    corners: None,
                };
                paints.push(rect(
                    [0.0, 0.0, f32::from(w), f32::from(h)],
                    [255, 0, 0, 255],
                ));
                let mut filter = display
                    .commands
                    .iter()
                    .find(|p| matches!(p, Paint::Backdrop { .. }))
                    .unwrap()
                    .clone();
                if let Paint::Backdrop { clip, .. } = &mut filter {
                    clip.bounds = [0.0, 0.0, 32.0, 32.0];
                }
                paints.extend([filter, Paint::PopBackdrop]);
                paints.extend(vec![Paint::PopOpacity; depth]);
                paints.push(rect([64.0, 64.0, 32.0, 32.0], [0, 0, 255, 255]));
                display.commands = paints;
                display.animated.clear();
                display.scale = 1.0;
                display.canvas = [255; 4];
                let mut slots = [None, None];
                let mut lists = [None, None];
                let mut compositor = None;
                let mut first = None;
                for revision in 0..3 {
                    let slot = revision % 2;
                    let mut job = presenter.offscreen(revision as u64, &display).unwrap();
                    job.capture = false;
                    job.compositor = compositor.take();
                    job.recycled = slots[slot].take();
                    job.list = lists[slot].take();
                    if revision == 2 {
                        let Some(Paint::Rect { color, .. }) = display.commands.last_mut() else {
                            unreachable!()
                        };
                        *color = [0, 255, 0, 255];
                        let boxes = display
                            .damage_since(&job.list.as_ref().unwrap().list, false)
                            .unwrap();
                        assert!(!boxes.is_empty());
                    }
                    let old = job.recycled.clone();
                    job.run(&display).unwrap();
                    if revision == 2 {
                        use crate::scene::composite::PLANS;
                        let before = PLANS.with(std::cell::Cell::get);
                        job.recycled = job.output.take();
                        job.run(&display).unwrap();
                        assert_eq!(PLANS.with(std::cell::Cell::get), before);
                    }
                    let output = job.output.unwrap();
                    if let Some(old) = old {
                        assert!(old.same(&output), "redraw should reuse its slot");
                    }
                    assert_eq!(output.flattened.len(), usize::from(w == 6016 && depth == 2));
                    let pixels = read_texture(&job.device, &job.queue, output.texture()).unwrap();
                    let at = (80 * usize::from(w) + 80) * 4;
                    assert_eq!(
                        &pixels[at..at + 4],
                        if revision == 2 {
                            &[0, 255, 0, 255]
                        } else {
                            &[0, 0, 255, 255]
                        }
                    );
                    let green = pixels[pixels.len() / 2 + 401];
                    assert_eq!(*first.get_or_insert(green), green);
                    assert!(green.abs_diff(if depth == 2 && w == 5120 { 191 } else { 127 }) <= 2);
                    slots[slot] = Some(output);
                    lists[slot] = job.list;
                    compositor = job.compositor;
                }
                // Simulate the last slot having needed the lease-limit retry. An
                // identical list still needs a whole draw to restore its groups.
                let mut surface = slots[0].take().unwrap();
                let frame = u64::from(w) * u64::from(h) * 4;
                let (retry, _) = display.composition_plan().unwrap().within(frame);
                surface.flattened = retry.flattened_layers().clone();
                let (device, queue) = presenter.device_queue().unwrap();
                let kept = composite::Kept {
                    surface,
                    boxes: vec![],
                    canvas: display.canvas,
                };
                let compositor = compositor.as_mut().unwrap();
                compositor
                    .render_display_over(&display, &device, &queue, Some(kept))
                    .unwrap();
                assert!(compositor.stats().draws > 0);
            }
        }
    }

    #[test]
    #[ignore = "requires a GPU with large textures"]
    fn large_displays_capture_the_full_device_frame() {
        use crate::session::tests::{check_large_pixels, large_display};
        let mut presenter = Presenter::headless(Context::default()).unwrap();
        let (_, _, pixels) = presenter.draw_offscreen(0, &wide_blur(7680, 2)).unwrap();
        let at = (24 * 7680 + 7600) * 4;
        assert_eq!(&pixels[at..at + 4], &[255, 0, 0, 255]);
        // Blurred or, on a device without the room, sharp: the frame draws either way.
        let side = crate::viewport::MAX_SIDE;
        let (_, _, pixels) = presenter.draw_offscreen(0, &wide_blur(side, 20)).unwrap();
        let at = (24 * usize::from(side) + 4096) * 4;
        assert!(pixels[at] > 180 && pixels[at + 1] < 100);
        for (width, height) in [(5120, 2880), (7680, 4320)] {
            let display = large_display(width, height);
            let (w, h, pixels) = presenter.draw_offscreen(1, &display).unwrap();
            assert_eq!((w, h), (u32::from(width), u32::from(height)));
            check_large_pixels(width, height, &pixels);
        }
    }

    #[test]
    fn suspend_releases_the_window_even_when_the_presenter_stays_alive() {
        let mut presenter = Presenter::headless(Context::default()).expect("GPU adapter required");
        let unused = || -> wgpu::SurfaceTarget<'static> { unreachable!("no surface expected") };
        let window = Arc::new(unused);
        let held = Arc::downgrade(&window);
        presenter.target = Some(SurfaceSource::Window {
            target: window,
            transparent: false,
        });
        presenter.trim();
        assert!(held.upgrade().is_some(), "trim must keep the window");
        presenter.suspend();
        assert!(held.upgrade().is_none(), "suspend kept its window");

        let invalid = Arc::new(unused);
        let refused = Arc::downgrade(&invalid);
        let result = presenter.resume(
            SurfaceSource::Window {
                target: invalid,
                transparent: false,
            },
            0,
            1,
        );
        assert!(result.is_err());
        assert!(refused.upgrade().is_none(), "failed bind kept its window");
    }

    #[test]
    fn video_layers_expire_with_their_targets_and_frames_with_their_device() {
        let mut presenter = Presenter::headless(Context::default()).unwrap();
        let (device, queue) = presenter.device_queue().unwrap();
        let key = "7700992/paused-picture";
        let picture = device::target_view(&device, 16, 9);
        let mut display = labelled("Video");
        display.commands.push(crate::scene::paint::Paint::Video {
            player: key.into(),
            bounds: [10.0, 10.0, 48.0, 27.0],
            radius: 0.0,
            fit: Default::default(),
            position: [0.5, 0.5],
        });
        let pipelines = video_quad::Pipelines::new(&device, device::TARGET_FORMAT);
        let plan = |p: &mut Presenter| {
            video::test_picture(key, &device, &picture);
            let placed = video_quad::placements(&display).unwrap();
            let mut draw = video_quad::Draw {
                device: &device,
                queue: &queue,
                renderer: &mut p.renderer,
                glyph_cache: &mut p.glyph_cache,
                images: &mut p.images,
                page_glyphs: Vec::new(),
            };
            p.video_plan =
                video_quad::plan(&mut draw, &pipelines, &display, &placed, &[], 1, 0).unwrap();
            assert!(p.video_plan.is_some());
            p.placed = Some(placed);
        };
        plan(&mut presenter);
        presenter.release_transient();
        assert!(presenter.video_plan.is_none() && presenter.placed.is_some());
        plan(&mut presenter);
        presenter.trim();
        assert!(presenter.video_plan.is_none() && presenter.placed.is_none());
        plan(&mut presenter);
        presenter.suspend();
        assert!(presenter.video_plan.is_none() && presenter.placed.is_none());

        let next = Presenter::headless(Context::default()).unwrap();
        let (replacement, other_queue) = next.device_queue().unwrap();
        video::test_picture(key, &device, &picture);
        assert_eq!(
            video::import_frames(&device, &queue, &display),
            (true, false)
        );
        assert!(video::frame_view(key, &device).is_some());
        // A capture can bind without importing. Check the device at consumption too.
        assert!(video::frame_view(key, &replacement).is_none());
        let mut bindings = vello_gpu::TextureBindings::new();
        video::bind(&display, &replacement, &mut bindings);
        assert!(!bindings.contains(video::texture_id(key)));
        video::bind(&display, &device, &mut bindings);
        assert!(bindings.contains(video::texture_id(key)));
        assert_eq!(
            video::import_frames(&replacement, &other_queue, &display),
            (true, true)
        );
        assert!(video::frame_view(key, &device).is_none());
        assert_eq!(
            video::import_frames(&replacement, &other_queue, &display),
            (true, false)
        );
        let fresh = device::target_view(&replacement, 16, 9);
        video::test_picture(key, &replacement, &fresh);
        video::discard_device(&device);
        assert_eq!(
            video::frame_view(key, &replacement).unwrap().texture(),
            fresh.texture()
        );
        video::discard_device(&replacement);
        assert!(video::frame_view(key, &replacement).is_none());
        video::forget_key(key);
    }

    #[test]
    fn video_refresh_resumes_on_the_tick_that_completes_the_last_present() {
        let fence = Arc::new(());
        let first = fence.clone();
        let second = fence.clone();
        assert!(video_pending(&fence, || drop(first)));
        assert!(!video_pending(&fence, || drop(second)));
        assert!(!video_pending(&fence, || panic!("idle queue polled")));
    }

    /// A page of a heading and a badge, one line of which reads `label`.
    fn labelled(label: &str) -> crate::DisplayList {
        let module = crate::session::tests::source(&format!(
            "function render(){{return h('view',{{style:{{width:160,height:120,backgroundColor:'#ffffff'}}}},h('text',{{}},'Heading'),h('view',{{style:{{width:60,height:24,borderRadius:6,backgroundColor:'#3366ff'}}}}),h('text',{{}},'{label}'))}}"
        ));
        crate::ViewSession::new(&module)
            .unwrap()
            .layout(160, 120, 2.0)
            .unwrap()
    }

    #[test]
    fn shrinking_the_shared_renderer_invalidates_other_pages_glyphs() {
        let context = Context::default();
        let mut first = Presenter::headless(context.clone()).expect("GPU adapter required");
        let mut second = Presenter::headless(context.clone()).unwrap();
        assert_eq!(context.renderer_count().unwrap(), 1);
        let display = labelled("First page");
        let mut job = first.offscreen(1, &display).unwrap();
        let pixels = |job: &PrepareJob| {
            read_texture(
                &job.device,
                &job.queue,
                job.target.as_ref().unwrap().texture(),
            )
            .unwrap()
        };
        job.run(&display).unwrap();
        let before = pixels(&job);
        // A video test running beside this one moves the epoch, which drops every page's scenes.
        let cached = |job: &mut PrepareJob, hide: &mut dyn FnMut()| loop {
            let epoch = job.scenes.video_epoch;
            hide();
            job.run(&display).unwrap();
            if job.scenes.video_epoch == epoch {
                return job.scene_cache_hit;
            }
        };
        assert!(
            cached(&mut job, &mut || first.release_transient()),
            "hiding one page must not reset the atlas"
        );

        context.shrink_renderers();
        second.draw_offscreen(1, &labelled("XYZ 123")).unwrap();
        job.run(&display).unwrap();
        assert!(!job.scene_cache_hit, "reused a scene from the old atlas");
        assert!(pixels(&job) == before, "text changed after memory pressure");
        assert!(
            cached(&mut job, &mut || ()),
            "new scenes should still be cached"
        );
    }

    #[test]
    fn a_frame_with_a_webview_hole_is_drawn_whole() {
        // The hole opens when the view gets ready, a change the list's damage does not see.
        let mut page = labelled("Count 1");
        assert!(redraws_in_place(&page, false, false));
        page.commands.push(crate::scene::paint::Paint::WebHole {
            key: "1/wv".into(),
            picture: crate::scene::webview::picture_src("1/wv"),
            bounds: [10.0, 10.0, 40.0, 40.0],
            radius: 0.0,
            corners: None,
            degraded: false,
        });
        assert!(!redraws_in_place(&page, false, false));
    }

    #[test]
    fn a_frame_drawn_over_the_last_where_it_changed_matches_it_drawn_whole() {
        let (before, after) = (labelled("Count 1"), labelled("Count 22"));
        let boxes = after.damage_since(&before, false).expect("a small change");
        assert!(!boxes.is_empty() && redraws_in_place(&after, false, false));
        let mut presenter = Presenter::headless(Context::default()).expect("GPU adapter required");
        let read = |job: &PrepareJob| {
            let target = job.target.as_ref().unwrap().texture();
            read_texture(&job.device, &job.queue, target).unwrap()
        };
        let mut kept = presenter.offscreen(1, &before).unwrap();
        kept.capture = false;
        kept.run(&before).unwrap();
        kept.run(&after).unwrap();
        assert!(kept.scenes.damaged(), "only the changed boxes were drawn");
        let mut whole = presenter.offscreen(2, &after).unwrap();
        whole.capture = false;
        whole.run(&after).unwrap();
        assert!(!whole.scenes.damaged());
        let (partial, full) = (read(&kept), read(&whole));
        let worst = partial
            .iter()
            .zip(&full)
            .map(|(a, b)| a.abs_diff(*b))
            .max()
            .unwrap();
        assert!(worst <= 1, "off by {worst}");
        // Drawn again unchanged, nothing is drawn and the pixels stay.
        kept.run(&after).unwrap();
        assert!(kept.pass_us.is_empty());
        assert_eq!(read(&kept), partial);
    }

    #[test]
    fn the_players_frames_are_no_damage_to_a_renderer_drawing_them_on_its_own() {
        let video = |x: f32| crate::scene::paint::Paint::Video {
            player: "9/webgpu:1".into(),
            bounds: [x, 40.0, 80.0, 60.0],
            radius: 0.0,
            fit: Default::default(),
            position: [0.5, 0.5],
        };
        let mut shown = labelled("Count 1");
        shown.commands.push(video(10.0));
        let next = shown.clone();
        assert_eq!(next.damage_but_frames(&shown), Some(vec![]));
        assert_ne!(
            next.damage_since(&shown, false),
            Some(vec![]),
            "a whole draw still redraws the player's box"
        );
        let mut moved = shown.clone();
        *moved.commands.last_mut().unwrap() = video(20.0);
        // Old box from x 10, new to x 100, at scale 2 with a pixel of margin, in the frame.
        assert_eq!(
            moved.damage_but_frames(&shown),
            Some(vec![[18, 78, 160, 120]])
        );
    }

    #[test]
    fn frames_alternate_slots_so_a_slot_redraws_over_the_frame_before_last() {
        use crate::renderer::gpu::scene::{Drawn, damage};
        let at = |x: u16| Drawn {
            base: 1,
            generation: 1,
            spans: [x, 0, x + 10, 10],
        };
        let (mut prepared, mut held) = ([None; 2], [None; 2]);
        let mut areas = Vec::new();
        for revision in 1..=4u64 {
            let slot = slot_for(prepared, revision);
            assert_eq!(slot, (revision as usize + 1) % 2);
            let now = Some(at(revision as u16 * 20));
            areas.push(damage(held[slot], now, 400, 400));
            prepared[slot] = Some(revision);
            held[slot] = now;
        }
        assert_eq!(areas[..2], [None, None]);
        // Revision 3 lands on revision 1's target: its box joins revision 1's, not 2's.
        assert_eq!(areas[2], Some([20, 0, 70, 10]));
        assert_eq!(areas[3], Some([40, 0, 90, 10]));
        assert_eq!(
            slot_for(prepared, 4),
            1,
            "a revision drawn again keeps its slot"
        );
    }

    #[test]
    fn a_page_that_loads_again_starts_its_frames_over() {
        assert!(!restarted([None, None], 1));
        assert!(!restarted([Some(3), Some(4)], 5), "the next frame");
        assert!(!restarted([Some(3), Some(4)], 4), "a frame drawn again");
        assert!(!restarted([Some(5), Some(4)], 5));
        assert!(restarted([Some(923), Some(924)], 2));
        assert!(restarted([Some(923), None], 2));
        // Forgotten, the new frames alternate slots again.
        let mut prepared = [None; 2];
        for revision in 2..=5u64 {
            let slot = slot_for(prepared, revision);
            assert_eq!(slot, revision as usize % 2);
            prepared[slot] = Some(revision);
        }
    }

    #[test]
    fn a_capture_reads_the_frame_on_screen() {
        assert_eq!(shown_slot([None, None], None), None);
        assert_eq!(shown_slot([Some(7), Some(8)], Some(7)), Some(0));
        assert_eq!(shown_slot([Some(7), Some(8)], Some(8)), Some(1));
        assert_eq!(
            shown_slot([Some(7), Some(8)], None),
            Some(1),
            "none shown yet"
        );
        assert_eq!(
            shown_slot([Some(9), Some(8)], Some(6)),
            Some(0),
            "the shown one is gone"
        );
    }

    #[test]
    fn a_new_video_frame_draws_whole_until_the_video_rests() {
        use crate::renderer::gpu::scene::{Drawn, damage};
        let still = Drawn {
            base: 1,
            generation: 1,
            spans: [0, 0, 10, 10],
        };
        let (mut prepared, mut drawn, mut quiet) = ([None; 2], [None; 2], VIDEO_QUIET_FRAMES);
        let mut damaged = Vec::new();
        let imports = [
            false, false, false, true, false, false, false, false, false, false,
        ];
        for (revision, imported) in (1..=10u64).zip(imports) {
            let slot = slot_for(prepared, revision);
            let held = drawn[slot].take();
            let now = video_rests(true, imported, quiet).then_some(still);
            damaged.push(damage(held, now, 400, 400).is_some());
            prepared[slot] = Some(revision);
            settle_video(&mut drawn, &mut quiet, imported);
            drawn[slot] = now;
        }
        assert_eq!(
            damaged,
            [
                false, false, true, false, false, false, false, false, true, true
            ],
            "a paused video redraws a box; a new frame draws whole until it rests again"
        );
        settle_video(&mut drawn, &mut quiet, true);
        assert_eq!(
            drawn, [None; 2],
            "a frame redrawn as video quads stales every slot"
        );
        assert!(!video_rests(true, false, quiet));
        assert!(
            video_rests(false, false, quiet),
            "a page with no video always rests"
        );
    }

    #[test]
    #[ignore = "requires a GPU adapter; run explicitly with --features gpu -- --ignored"]
    fn readback_packs_rows_and_undoes_premultiplied_alpha() {
        let domain = Context::default();
        let mut context = domain.lock().unwrap();
        let id = pollster::block_on(context.device(None)).expect("GPU adapter required");
        let device = &context.devices[id].device;
        let queue = &context.devices[id].queue;
        // 3 px wide: 12-byte rows that the copy pads to 256.
        let texture = crate::renderer::gpu::device::target_view(device, 3, 2)
            .texture()
            .clone();
        let pixels: Vec<u8> = [[255, 0, 0, 255], [64, 32, 0, 128], [0, 0, 0, 0]]
            .repeat(2)
            .concat();
        queue.write_texture(
            texture.as_image_copy(),
            &pixels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(12),
                rows_per_image: Some(2),
            },
            texture.size(),
        );
        let read = read_texture(device, queue, &texture).unwrap();
        assert_eq!(read.len(), 3 * 2 * 4);
        assert_eq!(&read[..12], &[255, 0, 0, 255, 128, 64, 0, 128, 0, 0, 0, 0]);
        assert_eq!(&read[..12], &read[12..]);
    }

    #[test]
    fn nothing_warms_before_a_sentinel_is_installed() {
        // No test in this binary installs one; a Metal Mac would otherwise warm.
        assert_eq!(Context::default().warm(), Ok(false));
        assert_eq!(Context::default().device_count(), Ok(0));
    }

    #[test]
    #[ignore = "requires a GPU adapter; run explicitly with --features gpu -- --ignored"]
    fn shared_context_reuses_device_after_original_owner_is_dropped() {
        let first = Context::default();
        let lifetime = Arc::downgrade(&first.0);
        let id =
            pollster::block_on(first.lock().unwrap().device(None)).expect("GPU adapter required");
        let second = first.clone();
        drop(first);
        assert!(lifetime.upgrade().is_some());
        assert_eq!(second.device_count().unwrap(), 1);
        {
            let mut context = second.lock().unwrap();
            assert_eq!(pollster::block_on(context.device(None)), Ok(id));
            assert_eq!(context.devices.len(), 1);
        }
        drop(second);
        assert!(
            lifetime.upgrade().is_none(),
            "no process-lifetime device retention"
        );
    }
    /// A modal's backdrop over a ready web view's hole covers it as on the CPU, and a capture
    /// draws the web view's picture where the hole would be.
    #[cfg(not(target_os = "android"))]
    #[test]
    #[ignore = "requires a GPU adapter; run explicitly with --features gpu -- --ignored"]
    fn a_web_hole_stays_under_later_paint_and_a_capture_draws_its_picture() {
        let page = |modal: bool| {
            let module = crate::session::tests::source(&format!(
                "function render(){{return h('page',{{style:{{backgroundColor:'#ffffff'}}}},h('webview',{{'aria-label':'Doc','data-testid':'wv',src:'https://example.com',style:{{width:100,height:100}}}}),h('view',{{style:{{position:'absolute',top:0,left:0,width:40,height:40,backgroundColor:'#ff0000'}}}}),{modal}&&h('dialog',{{open:true,'aria-label':'Sheet',style:{{width:20,height:20}}}},h('text',{{}},'x')))}}"
            ));
            let mut page = crate::ViewSession::new(&module).unwrap();
            let first = page.layout(120, 120, 1.0).unwrap();
            let wv = first
                .nodes
                .iter()
                .find(|n| n.test_id == "wv")
                .unwrap()
                .webview
                .clone()
                .unwrap();
            crate::scene::webview::set_ready(wv.scope, &wv.web_id, true);
            (page, wv)
        };
        let mut presenter = Presenter::headless(Context::default()).expect("GPU adapter required");
        let mut draw = |display: &crate::DisplayList| {
            let (width, _, pixels) = presenter.draw_offscreen(1, display).unwrap();
            move |x: usize, y: usize| -> [u8; 4] {
                let o = (y * width as usize + x) * 4;
                pixels[o..o + 4].try_into().unwrap()
            }
        };
        let (mut plain, wv) = page(false);
        let open = draw(&plain.layout(120, 120, 1.0).unwrap());
        assert_eq!(open(90, 90), [0, 0, 0, 0], "the hole");
        assert_eq!(
            open(10, 10),
            [255, 0, 0, 255],
            "a box painted over the hole"
        );

        let (mut covered, covered_wv) = page(true);
        let modal = covered.layout(120, 120, 1.0).unwrap();
        let cpu = modal.clone().rasterize().unwrap();
        let o = (90 * usize::from(cpu.pixels.width()) + 90) * 4;
        let backdrop = draw(&modal)(90, 90)[3];
        assert!(backdrop > 0, "the modal's backdrop covers the hole");
        assert_eq!(backdrop, cpu.pixels.data_as_u8_slice()[o + 3]);
        crate::scene::webview::set_ready(covered_wv.scope, &covered_wv.web_id, false);

        let mut green = vello_gpu::Pixmap::new(20, 20);
        for pixel in green.data_as_u8_slice_mut().as_chunks_mut::<4>().0 {
            pixel.copy_from_slice(&[0, 255, 0, 255]);
        }
        let key = crate::scene::webview::make_key(wv.scope, &wv.web_id);
        assert!(plain.bind_web_picture(&key, crate::scene::image::Bitmap::from_pixels(green)));
        let shown = plain.layout(120, 120, 1.0).unwrap();
        let mut capture = shown.clone();
        capture.web_pictures = true;
        let captured = draw(&capture);
        assert_eq!(captured(90, 90), [0, 255, 0, 255]);
        assert_eq!(captured(10, 10), [255, 0, 0, 255]);

        // A frame shown at the device's scale is kept for a capture all the same: the target
        // holds the hole, not the page under it.
        assert!(!presenter.retain(2, Box::new(shown)));
        let Capture::Offscreen(offscreen) = presenter.capture().unwrap() else {
            panic!("a web view frame was not kept for its capture");
        };
        let (width, _, pixels) = offscreen.draw().unwrap();
        let o = (90 * width as usize + 90) * 4;
        assert_eq!(
            pixels[o..o + 4],
            [0, 255, 0, 255],
            "the capture draws the picture"
        );
        crate::scene::webview::set_ready(wv.scope, &wv.web_id, false);
    }
    #[test]
    #[ignore = "requires a GPU adapter; run explicitly with --features gpu -- --ignored"]
    fn a_slanted_word_draws_the_same_after_its_upright_twin() {
        let page = |style: &str| {
            let module = crate::session::tests::source(&format!(
                "function render(){{return h('view',{{style:{{padding:4,backgroundColor:'#ffffff'}}}},h('text',{{style:{{fontSize:24{style}}}}},'evening'))}}"
            ));
            crate::ViewSession::new(&module)
                .unwrap()
                .layout(160, 48, 2.0)
                .unwrap()
        };
        let upright = page("");
        let slanted = page(",fontStyle:'italic'");
        let mut fresh = Presenter::headless(Context::default()).expect("GPU adapter required");
        let alone = fresh.draw_offscreen(1, &slanted).unwrap().2;
        let mut shared = Presenter::headless(Context::default()).expect("GPU adapter required");
        let first = shared.draw_offscreen(1, &upright).unwrap().2;
        assert_ne!(first, alone, "the slant shows");
        let after = shared.draw_offscreen(1, &slanted).unwrap().2;
        assert!(
            after == alone,
            "a slanted glyph drew from its upright twin's atlas entry"
        );
    }
    /// A page laid out at 3x shown at another scale: its capture is still the device's pixels,
    /// the same bytes as a draw at 3x, and the kept frame goes on drawing at the shown scale.
    #[test]
    #[ignore = "requires a GPU adapter; run explicitly with --features gpu -- --ignored"]
    fn a_capture_is_the_devices_pixels_whatever_scale_the_surface_shows() {
        let module = crate::session::tests::source(
            "function render(){return h('view',{style:{padding:3,backgroundColor:'#ffffff'}},h('text',{style:{fontSize:11}},'Sharp text'),h('view',{style:{height:6,borderWidth:1,borderColor:'#333333',borderRadius:2}}))}",
        );
        let mut page = crate::ViewSession::new(&module).unwrap();
        let laid_out = page.layout(120, 90, 3.0).unwrap();
        let mut presenter = Presenter::headless(Context::default()).expect("GPU adapter required");
        let (width, height, device) = presenter.draw_offscreen(1, &laid_out).unwrap();
        assert_eq!((width, height), (120, 90));
        assert!(
            device
                .as_chunks::<4>()
                .0
                .iter()
                .any(|p| p[..3] != [255, 255, 255])
        );
        for live in [1.0, 1.25, 2.0, 3.0] {
            let mut shown = laid_out.clone();
            shown.raster_at(live);
            let expected = ((40.0 * live).round() as u16, (30.0 * live).round() as u16);
            assert_eq!((shown.width, shown.height), expected, "live {live}");
            presenter.retained = Some((2, Box::new(shown)));
            if live == 3.0 {
                // Shown at the device's scale: the target holds the capture, and here there is none.
                assert!(matches!(
                    presenter.capture().unwrap(),
                    Capture::Pixels(None)
                ));
                continue;
            }
            let Capture::Offscreen(offscreen) = presenter.capture().unwrap() else {
                panic!("live {live}: no offscreen capture");
            };
            let (width, height, pixels) = offscreen.draw().unwrap();
            assert_eq!((width, height), (120, 90), "live {live}");
            assert!(
                pixels == device,
                "live {live}: the capture differs from a draw at 3x"
            );
            let (_, kept) = presenter.retained.as_ref().expect("the frame is kept");
            assert_eq!(
                (kept.width, kept.height, kept.scale),
                (expected.0, expected.1, live)
            );
        }
    }

    #[cfg(not(target_os = "android"))]
    #[test]
    #[ignore = "requires a GPU adapter; run explicitly with --features gpu -- --ignored"]
    fn a_canvas_shadow_preserves_the_source_at_the_canvas_edge() {
        let mut presenter = Presenter::headless(Context::default()).expect("GPU adapter required");
        for effect in [
            "ctx.shadowColor='#0000ff';ctx.shadowOffsetX=16;ctx.shadowOffsetY=16",
            "ctx.filter='drop-shadow(16px 16px 0 #0000ff)'",
        ] {
            let module = crate::session::tests::source(&format!(
                "function render(){{return h('page',{{style:{{backgroundColor:'#ffffff',paddingTop:37,paddingLeft:13}}}},h('canvas',{{paint:ctx=>{{{effect};ctx.fillStyle='#ff0000';ctx.fillRect(8,8,40,40)}},'aria-label':'Pad',style:{{width:60,height:60}}}}))}}"
            ));
            let mut page = crate::ViewSession::new(&module).unwrap();
            page.layout(240, 240, 2.0).unwrap();
            page.report_frame_events().unwrap();
            let display = page.prepare_native(240, 240, 2.0, false, None, Ok).unwrap();
            let (width, _, gpu) = presenter.draw_offscreen(1, &display).unwrap();
            let rgb = |x: usize, y: usize| {
                let start = ((37 + y) * 2 * width as usize + (13 + x) * 2) * 4;
                &gpu[start..start + 3]
            };
            assert_eq!(rgb(12, 12), [255, 0, 0], "{effect}: source");
            assert_eq!(rgb(56, 56), [0, 0, 255], "{effect}: shadow");
            assert_eq!(rgb(62, 56), [255, 255, 255], "{effect}: outside canvas");
        }
    }

    /// A blurred canvas shadow on the GPU against the CPU reference: moved down the page, at
    /// scale 2, in a translated and clipped square as the showcase draws it.
    #[cfg(not(target_os = "android"))]
    #[test]
    #[ignore = "requires a GPU adapter; run explicitly with --features gpu -- --ignored"]
    fn a_blurred_canvas_shadow_matches_the_cpu_reference() {
        let square = "ctx.translate(80,20);ctx.beginPath();ctx.rect(0,0,76,76);ctx.clip();ctx.fillStyle='#ffffff';ctx.fillRect(0,0,76,76);";
        for paint in [
            "ctx.shadowColor='#000000';ctx.shadowBlur=12;ctx.fillStyle='#ff0000';ctx.fillRect(18,18,40,40)",
            "ctx.shadowColor='#000000';ctx.shadowBlur=12;ctx.shadowOffsetX=10;ctx.fillStyle='#ff0000';ctx.fillRect(18,18,40,40)",
            "ctx.filter='drop-shadow(0 0 12px #000000)';ctx.fillStyle='#ff0000';ctx.fillRect(18,18,40,40)",
            "ctx.filter='blur(4px)';ctx.fillStyle='#ff0000';ctx.fillRect(18,18,40,40)",
        ] {
            let module = crate::session::tests::source(&format!(
                "function render(){{return h('page',{{style:{{backgroundColor:'#ffffff',paddingTop:37,paddingLeft:13}}}},h('canvas',{{paint:ctx=>{{{square}{paint}}},'aria-label':'Pad',style:{{width:200,height:120}}}}))}}"
            ));
            let mut page = crate::ViewSession::new(&module).unwrap();
            page.layout(480, 360, 2.0).unwrap();
            page.report_frame_events().unwrap();
            let display = page.prepare_native(480, 360, 2.0, false, None, Ok).unwrap();
            let cpu = display.clone().rasterize().unwrap();
            let cpu = cpu.pixels.data_as_u8_slice().to_vec();
            let mut presenter =
                Presenter::headless(Context::default()).expect("GPU adapter required");
            let (width, _, gpu) = presenter.draw_offscreen(1, &display).unwrap();
            let width = width as usize;
            // Green of the point (x, y) in the square, in device pixels.
            let at = |pixels: &[u8], x: usize, y: usize| {
                pixels[(((37 + 20 + y) * 2) * width + (13 + 80 + x) * 2) * 4 + 1]
            };
            // Both edges of an unmoved blurred shadow fade alike, whatever clip is open.
            if !paint.contains("Offset") {
                let (left, right) = (at(&cpu, 15, 38), at(&cpu, 61, 38));
                assert!(
                    left.abs_diff(right) <= 16,
                    "{paint}: cpu edges {left} and {right}"
                );
            }
            for (x, y) in [(10, 38), (38, 10), (66, 38), (38, 66), (12, 12), (64, 64)] {
                let (c, g) = (at(&cpu, x, y), at(&gpu, x, y));
                assert!(
                    c.abs_diff(g) <= 16,
                    "{paint}: green at ({x}, {y}): cpu {c}, gpu {g}"
                );
            }
        }
    }
}
