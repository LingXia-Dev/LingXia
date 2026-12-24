//! Windows terminal GPU host adapter: DirectComposition child window + DirectWrite fonts
//! backed by the shared `lingxia_terminal::gpu` (`wgpu` + WGSL) renderer.

mod text;

use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::ptr::NonNull;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock};

use lingxia_terminal::gpu::{
    DrawBatch, FontMetrics, GpuContext, GpuSurface, GridPoint as GpuGridPoint, ImageDraw,
    PaneBuilder, PaneChrome, PaneView as GpuPaneView, Quad, Rect,
    SearchHighlight as GpuSearchHighlight, Selection as GpuSelection, TerminalPipeline, TextureId,
    image_draws, solid_quad, srgb_to_linear, srgb_to_linear_alpha,
};
use lingxia_terminal::{TerminalFrame, TerminalImageSnapshot};

use crate::dpi::px;

use super::terminal_grid::{
    GRID_DEFAULT_BACKGROUND, GRID_DIM_FOREGROUND_PERCENT, PANE_DROP_TARGET_COLOR, PaneView,
    SCROLLBAR_MARGIN, SCROLLBAR_MAX_THUMB, SCROLLBAR_MIN_THUMB, SCROLLBAR_WIDTH, grid_padding,
};
use text::Fonts;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice2, IDCompositionDesktopDevice, IDCompositionRectangleClip,
    IDCompositionTarget, IDCompositionVisual, IDCompositionVisual2,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, HTTRANSPARENT, HWND_TOP, PostMessageW,
    RegisterClassW, SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOZORDER, SetParent,
    SetWindowPos, ShowWindow, WM_CLOSE, WM_ERASEBKGND, WM_NCHITTEST, WNDCLASSW, WS_CHILD,
    WS_CLIPSIBLINGS, WS_EX_NOREDIRECTIONBITMAP,
};
use windows::core::{IUnknown, Interface, PCWSTR, Result, w};

/// Render a panel's terminal body.
pub(super) fn present(
    parent: HWND,
    panel_id: &str,
    body: RECT,
    radii: [i32; 4],
    cursor: Option<(i32, i32)>,
) {
    register_captures();
    let mut registry = surface_registry();
    if !registry.permits_present(panel_id) {
        return;
    }
    let surface = match registry.surfaces.entry(panel_id.to_string()) {
        Entry::Occupied(entry) => entry.into_mut(),
        Entry::Vacant(entry) => match Surface::new(parent) {
            Ok(surface) => entry.insert(surface),
            Err(error) => {
                log::error!("terminal GPU surface unavailable: {error}");
                return;
            }
        },
    };
    super::terminal_grid::set_panel_body(panel_id, body);
    super::terminal_panel::place_terminal_search(panel_id);
    if let Err(error) = surface.present(parent, panel_id, body, radii, cursor) {
        log::error!("terminal GPU present failed: {error}");
        let worked = surface.presented;
        registry.surfaces.remove(panel_id);
        drop(registry);
        // Such as after a driver update: a new surface gets a new device.
        if worked {
            super::terminal_panel::invalidate_panel(panel_id);
        }
    } else {
        surface.presented = true;
    }
}

/// Offer the composited grid to screenshots (`BitBlt` cannot see a DirectComposition surface).
fn captures_for_window(window_id: usize) -> Vec<lingxia_windows_contract::WindowsSurfaceCapture> {
    let mut registry = surface_registry();
    registry
        .surfaces
        .values_mut()
        .filter(|surface| surface.visible && surface.parent.0 as usize == window_id)
        .filter_map(Surface::capture)
        .collect()
}

fn register_captures() {
    static REGISTERED: OnceLock<()> = OnceLock::new();
    REGISTERED.get_or_init(|| {
        lingxia_windows_contract::register_surface_capture_provider(captures_for_window);
    });
}

/// Admit paints for a newly opened panel.
pub(super) fn activate_panel(panel_id: &str) {
    surface_registry().activate(panel_id);
}

/// Take a hidden panel's surface off screen: a composited child covers whatever is laid out
/// under it until its own window hides.
pub(crate) fn hide_panel(panel_id: &str) {
    let parent = surface_registry()
        .surfaces
        .get(panel_id)
        .map(|surface| surface.parent.0 as isize);
    let Some(parent) = parent else {
        return;
    };
    let panel_id = panel_id.to_string();
    lingxia_windows_contract::post_to_window_thread(
        parent,
        Box::new(move || {
            // Shown again before this ran.
            if crate::window_host::is_panel_visible(&panel_id) {
                return;
            }
            if let Some(surface) = surface_registry().surfaces.get_mut(&panel_id) {
                surface.hide();
            }
        }),
    );
}

/// Tear down a panel's surface when the panel closes.
pub(super) fn drop_panel(panel_id: &str) {
    let surface = surface_registry().retire(panel_id);
    if let Some(surface) = surface {
        // A window is destroyed only by the thread that created it, and panels close from any.
        lingxia_windows_contract::post_to_window_thread(
            surface.parent.0 as isize,
            Box::new(move || drop(surface)),
        );
    }
}

/// Release image textures owned by a pane that has left the panel.
pub(super) fn drop_session(session_id: u64) {
    let mut registry = surface_registry();
    for surface in registry.surfaces.values_mut() {
        let removed: Vec<TextureId> = surface
            .images
            .iter()
            .filter_map(|((session, _), cached)| (*session == session_id).then_some(cached.texture))
            .collect();
        for id in removed {
            surface.pipeline.remove_texture(id);
        }
        surface
            .images
            .retain(|(session, _), _| *session != session_id);
        surface.image_generations.remove(&session_id);
    }
}

/// Cell size of the font in effect, so the facade can size PTYs and hit-test
/// without waiting for a frame.
pub(super) fn cell_size() -> Option<(i32, i32)> {
    cell_size_exact().map(|(width, height)| (width as i32, height as i32))
}

pub(super) fn cell_size_exact() -> Option<(f32, f32)> {
    let mut slot = shared_fonts()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let fonts = ensure_fonts(&mut slot).ok()?;
    let metrics = fonts.fonts.metrics;
    Some((metrics.cell_width, metrics.line_height))
}

/// Topmost Kitty image under a host-client point.
pub(super) fn image_id_at(
    frame: &TerminalFrame,
    images: &TerminalImageSnapshot,
    view: PaneView,
    rect: RECT,
    cell: (f32, f32),
    point: (i32, i32),
) -> Option<u32> {
    lingxia_terminal::gpu::image_id_at(
        frame,
        images,
        to_gpu_view(view),
        to_gpu_rect(rect),
        grid_padding(),
        cell,
        point,
    )
}

#[derive(Default)]
struct SurfaceRegistry {
    surfaces: HashMap<String, Surface>,
    active_panels: HashSet<String>,
}

impl SurfaceRegistry {
    fn activate(&mut self, panel_id: &str) {
        self.active_panels.insert(panel_id.to_string());
    }

    fn retire(&mut self, panel_id: &str) -> Option<Surface> {
        self.active_panels.remove(panel_id);
        self.surfaces.remove(panel_id)
    }

    fn permits_present(&self, panel_id: &str) -> bool {
        self.active_panels.contains(panel_id)
    }
}

fn surface_registry() -> MutexGuard<'static, SurfaceRegistry> {
    static REGISTRY: OnceLock<Mutex<SurfaceRegistry>> = OnceLock::new();
    REGISTRY
        .get_or_init(|| Mutex::new(SurfaceRegistry::default()))
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The configured font at one display scale.
struct SharedFonts {
    fonts: Fonts,
    /// Configuration generation `fonts` was built from.
    generation: u64,
    /// Changes whenever `fonts` does: glyph slots mean nothing across two builds.
    revision: u64,
}

/// Fonts by chrome scale in thousandths. Windows on two monitors keep one each.
type FontsByScale = HashMap<u32, SharedFonts>;

fn shared_fonts() -> &'static Mutex<FontsByScale> {
    static FONTS: OnceLock<Mutex<FontsByScale>> = OnceLock::new();
    FONTS.get_or_init(|| Mutex::new(HashMap::new()))
}

struct CachedImage {
    revision: u64,
    width: u32,
    height: u32,
    texture: TextureId,
}

struct ControlTextures {
    scale: f64,
    close_icon: Option<TextureId>,
    close_background: TextureId,
}

/// One panel's composited surface: child window, DirectComposition tree, and shared `wgpu` surface.
struct Surface {
    hwnd: HWND,
    composition: IDCompositionDesktopDevice,
    target: IDCompositionTarget,
    _visual: IDCompositionVisual2,
    clip: IDCompositionRectangleClip,
    gpu_surface: GpuSurface,
    pipeline: TerminalPipeline,
    fonts_revision: u64,
    parent: HWND,
    presented: bool,
    visible: bool,
    bounds: RECT,
    radii: [i32; 4],
    quads: Vec<Quad>,
    batches: Vec<DrawBatch>,
    images: HashMap<(u64, u32), CachedImage>,
    image_generations: HashMap<u64, u64>,
    /// Split-control textures and the scale they were drawn at.
    controls: Option<ControlTextures>,
    background: u32,
}

unsafe impl Send for Surface {}

impl Surface {
    fn hide(&mut self) {
        self.visible = false;
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
    }

    fn new(parent: HWND) -> std::result::Result<Self, String> {
        unsafe {
            let window = NewWindow(create_surface_window(parent).map_err(|e| e.to_string())?);
            let hwnd = window.0;
            let composition: IDCompositionDesktopDevice =
                DCompositionCreateDevice2(None::<&IUnknown>).map_err(|e| e.to_string())?;
            let target = composition
                .CreateTargetForHwnd(hwnd, true)
                .map_err(|e| e.to_string())?;
            let visual = composition.CreateVisual().map_err(|e| e.to_string())?;
            let clip = composition
                .CreateRectangleClip()
                .map_err(|e| e.to_string())?;
            visual.SetClip(&clip).map_err(|e| e.to_string())?;
            target.SetRoot(&visual).map_err(|e| e.to_string())?;

            let visual_ptr = NonNull::new(visual.as_raw())
                .ok_or_else(|| "DirectComposition visual pointer was null".to_string())?;
            let gpu_surface =
                GpuSurface::from_composition_visual(&GpuContext::shared(), visual_ptr, 1, 1)?;
            composition.Commit().map_err(|e| e.to_string())?;
            let pipeline =
                TerminalPipeline::new(&gpu_surface, lingxia_view::renderer::gpu::create_texture);
            std::mem::forget(window);

            Ok(Self {
                hwnd,
                composition,
                target,
                _visual: visual,
                clip,
                gpu_surface,
                pipeline,
                fonts_revision: u64::MAX,
                parent,
                presented: false,
                visible: false,
                bounds: RECT::default(),
                radii: [0; 4],
                quads: Vec::new(),
                batches: Vec::new(),
                images: HashMap::new(),
                image_generations: HashMap::new(),
                controls: None,
                background: GRID_DEFAULT_BACKGROUND,
            })
        }
    }

    fn present(
        &mut self,
        parent: HWND,
        panel_id: &str,
        body: RECT,
        radii: [i32; 4],
        cursor: Option<(i32, i32)>,
    ) -> std::result::Result<(), String> {
        let width = (body.right - body.left).max(1);
        let height = (body.bottom - body.top).max(1);
        let needs_commit = self.place(parent, body, radii, width, height)?;

        let mut slot = shared_fonts()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let fonts = ensure_fonts(&mut slot).map_err(|e| e.to_string())?;
        if fonts.revision != self.fonts_revision {
            self.pipeline.reset_glyphs();
            self.fonts_revision = fonts.revision;
        } else {
            self.pipeline.prepare_frame();
        }
        let metrics = fonts.fonts.metrics;
        let chrome_colors = lingxia_terminal_config::runtime::current_chrome();
        let pane_chrome = PaneChrome {
            cursor: chrome_colors.cursor,
            selection_background: chrome_colors.selection_background,
            selection_foreground: chrome_colors.selection_foreground,
            padding: grid_padding(),
            dim_percent: GRID_DIM_FOREGROUND_PERCENT,
            scrollbar_width: px(SCROLLBAR_WIDTH),
            scrollbar_margin: px(SCROLLBAR_MARGIN),
            scrollbar_min_thumb: px(SCROLLBAR_MIN_THUMB),
            scrollbar_max_thumb: px(SCROLLBAR_MAX_THUMB),
        };

        self.quads.clear();
        self.batches.clear();
        let panes = super::terminal_panel::active_pane_frames(panel_id, body);
        let multi = panes.len() > 1;
        let (drag_source, drop_target) = super::terminal_panel::pane_drag_visuals(panel_id, body);
        let mut background = GRID_DEFAULT_BACKGROUND;
        for pane in &panes {
            let rect = Rect {
                left: pane.rect.left - body.left,
                top: pane.rect.top - body.top,
                right: pane.rect.right - body.left,
                bottom: pane.rect.bottom - body.top,
            };
            let dim = (multi && !pane.focused) || drag_source == Some(pane.session_id);
            let win_rect = RECT {
                left: rect.left,
                top: rect.top,
                right: rect.right,
                bottom: rect.bottom,
            };
            super::terminal_grid::with_pane(
                pane.session_id,
                win_rect,
                (metrics.cell_width as i32, metrics.line_height as i32),
                |frame, images, view, selection, search, link| {
                    if pane.focused || !multi {
                        background = frame.default_bg >> 8;
                    }
                    self.sync_images(pane.session_id, images);
                    let mut pane_quads = Vec::new();
                    let gpu_selection = selection.map(|(s, e, block)| GpuSelection {
                        start: GpuGridPoint {
                            row: s.row,
                            col: s.col,
                        },
                        end: GpuGridPoint {
                            row: e.row,
                            col: e.col,
                        },
                        block,
                    });
                    let gpu_search: Vec<GpuSearchHighlight> = search
                        .iter()
                        .map(|h| GpuSearchHighlight {
                            row: h.row,
                            start_col: h.start_col,
                            end_col: h.end_col,
                            active: h.active,
                        })
                        .collect();
                    let gpu_view = to_gpu_view(view);
                    let mut builder = PaneBuilder {
                        quads: &mut pane_quads,
                        fonts: &mut fonts.fonts,
                        atlas: self.pipeline.atlas_mut(),
                        metrics,
                        chrome: pane_chrome,
                    };
                    let foreground_start =
                        builder.pane(frame, gpu_view, gpu_selection, &gpu_search, rect, dim);
                    builder.link(link, rect, frame.default_fg >> 8);
                    self.append_pane(
                        pane.session_id,
                        frame,
                        images,
                        gpu_view,
                        rect,
                        pane_quads,
                        foreground_start,
                        metrics,
                    );
                },
            );
        }

        if multi {
            self.append_split_controls(&panes, body, chrome_colors.text_muted, cursor);
        }

        if let Some(target) = drop_target {
            let rect = Rect {
                left: target.left - body.left,
                top: target.top - body.top,
                right: target.right - body.left,
                bottom: target.bottom - body.top,
            };
            let start = self.quads.len();
            let mut builder = PaneBuilder {
                quads: &mut self.quads,
                fonts: &mut fonts.fonts,
                atlas: self.pipeline.atlas_mut(),
                metrics,
                chrome: pane_chrome,
            };
            builder.outline(rect, px(2) as f32, PANE_DROP_TARGET_COLOR);
            if self.quads.len() > start {
                self.batches.push(DrawBatch {
                    range: start..self.quads.len(),
                    texture: None,
                    linear: false,
                });
            }
        }

        self.background = background;
        let reconfigured =
            self.gpu_surface
                .present(&mut self.pipeline, background, &self.quads, &self.batches)?;
        // Commit DirectComposition *after* presenting the first frame at the new
        // size (or after Outdated swapchain reconfiguration) so DWM never samples
        // an unpresented backbuffer.
        if needs_commit || reconfigured {
            unsafe {
                self.composition.Commit().map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    }

    fn place(
        &mut self,
        parent: HWND,
        body: RECT,
        radii: [i32; 4],
        width: i32,
        height: i32,
    ) -> std::result::Result<bool, String> {
        let mut needs_commit = false;
        unsafe {
            if parent != self.parent {
                SetParent(self.hwnd, Some(parent)).map_err(|e| e.to_string())?;
                self.parent = parent;
                self.bounds = RECT::default();
            }
            if self.bounds != body {
                SetWindowPos(
                    self.hwnd,
                    Some(HWND_TOP),
                    body.left,
                    body.top,
                    width,
                    height,
                    SWP_NOACTIVATE | SWP_NOZORDER,
                )
                .map_err(|e| e.to_string())?;
                self.bounds = body;
                if self.gpu_surface.resize(width as u32, height as u32)? {
                    self.radii = [i32::MIN; 4];
                    needs_commit = true;
                }
            }
            if !self.visible {
                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                self.visible = true;
            }
            if radii != self.radii {
                self.clip.SetLeft2(0.0).map_err(|e| e.to_string())?;
                self.clip.SetTop2(0.0).map_err(|e| e.to_string())?;
                self.clip
                    .SetRight2(width as f32)
                    .map_err(|e| e.to_string())?;
                self.clip
                    .SetBottom2(height as f32)
                    .map_err(|e| e.to_string())?;
                self.clip
                    .SetTopLeftRadiusX2(radii[0] as f32)
                    .map_err(|e| e.to_string())?;
                self.clip
                    .SetTopLeftRadiusY2(radii[0] as f32)
                    .map_err(|e| e.to_string())?;
                self.clip
                    .SetTopRightRadiusX2(radii[1] as f32)
                    .map_err(|e| e.to_string())?;
                self.clip
                    .SetTopRightRadiusY2(radii[1] as f32)
                    .map_err(|e| e.to_string())?;
                self.clip
                    .SetBottomRightRadiusX2(radii[2] as f32)
                    .map_err(|e| e.to_string())?;
                self.clip
                    .SetBottomRightRadiusY2(radii[2] as f32)
                    .map_err(|e| e.to_string())?;
                self.clip
                    .SetBottomLeftRadiusX2(radii[3] as f32)
                    .map_err(|e| e.to_string())?;
                self.clip
                    .SetBottomLeftRadiusY2(radii[3] as f32)
                    .map_err(|e| e.to_string())?;
                self.radii = radii;
                needs_commit = true;
            }
        }
        Ok(needs_commit)
    }

    fn append_split_controls(
        &mut self,
        panes: &[super::terminal_panel::PaneFrame],
        body: RECT,
        color: u32,
        cursor: Option<(i32, i32)>,
    ) {
        let scale = crate::dpi::chrome_scale();
        if self
            .controls
            .as_ref()
            .is_none_or(|controls| controls.scale != scale)
        {
            if let Some(stale) = self.controls.take() {
                for texture in stale.close_icon.into_iter().chain([stale.close_background]) {
                    self.pipeline.remove_texture(texture);
                }
            }
            self.controls = Some(ControlTextures {
                scale,
                close_icon: upload_design_icon_texture(
                    &mut self.pipeline,
                    crate::WindowsDesignIcon::CloseX,
                    px(16) as u32,
                ),
                close_background: upload_circle_texture(&mut self.pipeline, px(24) as u32),
            });
        }
        let Some(controls) = self.controls.as_ref() else {
            return;
        };
        let icon = controls.close_icon;
        let close_background = controls.close_background;
        let dot = px(3) as f32;
        let solid_uv = self.pipeline.solid_uv();
        for pane in panes
            .iter()
            .filter(|pane| pane_controls_visible(pane.rect, cursor))
        {
            let handle = super::terminal_panel::pane_drag_handle_rect(pane.rect);
            let center_x = (handle.left + handle.right) as f32 / 2.0 - body.left as f32;
            let y = (handle.top + handle.bottom) as f32 / 2.0 - body.top as f32;
            let start = self.quads.len();
            for offset in [px(-7), 0, px(7)] {
                self.quads.push(solid_quad(
                    center_x + offset as f32 - dot / 2.0,
                    y - dot / 2.0,
                    dot,
                    dot,
                    color,
                    solid_uv,
                ));
            }
            self.batches.push(DrawBatch {
                range: start..self.quads.len(),
                texture: None,
                linear: false,
            });
            let close = super::terminal_panel::pane_close_button_rect(pane.rect);
            {
                let size = px(24) as f32;
                let x = (close.left + close.right) as f32 / 2.0 - body.left as f32 - size / 2.0;
                let y = (close.top + close.bottom) as f32 / 2.0 - body.top as f32 - size / 2.0;
                let hovered = cursor.is_some_and(|(x, y)| {
                    x >= close.left && x < close.right && y >= close.top && y < close.bottom
                });
                let start = self.quads.len();
                self.quads.push(Quad {
                    rect: [x.round(), y.round(), size, size],
                    color: srgb_to_linear_alpha(color, if hovered { 0.16 } else { 0.09 }),
                    uv: [0.0, 0.0, 1.0, 1.0],
                    params: [0.0; 4],
                });
                self.batches.push(DrawBatch {
                    range: start..start + 1,
                    texture: Some(close_background),
                    linear: true,
                });
            }
            if let Some(texture) = icon {
                let size = px(14) as f32;
                let x = (close.left + close.right) as f32 / 2.0 - body.left as f32 - size / 2.0;
                let y = (close.top + close.bottom) as f32 / 2.0 - body.top as f32 - size / 2.0;
                let start = self.quads.len();
                self.quads.push(Quad {
                    rect: [x.round(), y.round(), size, size],
                    color: srgb_to_linear(color),
                    uv: [0.0, 0.0, 1.0, 1.0],
                    params: [0.0; 4],
                });
                self.batches.push(DrawBatch {
                    range: start..start + 1,
                    texture: Some(texture),
                    linear: true,
                });
            }
        }
    }

    fn sync_images(&mut self, session_id: u64, snapshot: &TerminalImageSnapshot) {
        if self.image_generations.get(&session_id) == Some(&snapshot.generation) {
            return;
        }
        // Most changes only move images, or add one to many.
        let pipeline = &mut self.pipeline;
        self.images.retain(|(session, id), cached| {
            let kept = *session != session_id
                || snapshot
                    .images
                    .iter()
                    .any(|image| image.id == *id && image.revision == cached.revision);
            if !kept {
                pipeline.remove_texture(cached.texture);
            }
            kept
        });
        for image in &snapshot.images {
            if self.images.contains_key(&(session_id, image.id)) {
                continue;
            }
            match self.pipeline.upload_png_texture(&image.png) {
                Ok((texture, width, height)) => {
                    self.images.insert(
                        (session_id, image.id),
                        CachedImage {
                            revision: image.revision,
                            width,
                            height,
                            texture,
                        },
                    );
                }
                Err(error) => log::warn!(
                    "terminal image {} for session {} could not be decoded: {}",
                    image.id,
                    session_id,
                    error
                ),
            }
        }
        self.image_generations
            .insert(session_id, snapshot.generation);
    }

    #[allow(clippy::too_many_arguments)]
    fn append_pane(
        &mut self,
        session_id: u64,
        frame: &TerminalFrame,
        images: &TerminalImageSnapshot,
        view: GpuPaneView,
        rect: Rect,
        pane_quads: Vec<Quad>,
        foreground_start: usize,
        metrics: FontMetrics,
    ) {
        let background_end = foreground_start.min(pane_quads.len());
        self.append_atlas_batch(&pane_quads[..background_end]);

        let placements = image_draws(
            frame,
            images,
            view,
            rect,
            grid_padding(),
            (metrics.cell_width, metrics.line_height),
        );
        for placement in placements.iter().filter(|placement| placement.z_index < 0) {
            self.append_image(session_id, *placement);
        }

        self.append_atlas_batch(&pane_quads[background_end..]);
        for placement in placements.iter().filter(|placement| placement.z_index >= 0) {
            self.append_image(session_id, *placement);
        }
    }

    fn append_atlas_batch(&mut self, quads: &[Quad]) {
        if quads.is_empty() {
            return;
        }
        let start = self.quads.len();
        self.quads.extend_from_slice(quads);
        self.batches.push(DrawBatch {
            range: start..self.quads.len(),
            texture: None,
            linear: false,
        });
    }

    fn append_image(&mut self, session_id: u64, placement: ImageDraw) {
        let Some(image) = self.images.get(&(session_id, placement.image_id)) else {
            return;
        };
        let start = self.quads.len();
        self.quads.push(Quad {
            rect: placement.destination,
            color: [1.0; 4],
            uv: [
                placement.source[0] / image.width as f32,
                placement.source[1] / image.height as f32,
                (placement.source[0] + placement.source[2]) / image.width as f32,
                (placement.source[1] + placement.source[3]) / image.height as f32,
            ],
            params: [1.0, 0.0, 0.0, 0.0],
        });
        self.batches.push(DrawBatch {
            range: start..start + 1,
            texture: Some(image.texture),
            linear: true,
        });
    }

    fn capture(&mut self) -> Option<lingxia_windows_contract::WindowsSurfaceCapture> {
        let (width, height) = self.gpu_surface.size();
        if width == 0 || height == 0 {
            return None;
        }
        let pixels = match self.gpu_surface.capture_bgra(
            &mut self.pipeline,
            self.background,
            &self.quads,
            &self.batches,
        ) {
            Ok(pixels) => pixels,
            Err(error) => {
                log::warn!("terminal capture failed: {error}");
                return None;
            }
        };
        Some(lingxia_windows_contract::WindowsSurfaceCapture {
            x: self.bounds.left,
            y: self.bounds.top,
            width,
            height,
            pixels,
        })
    }
}

/// A window that goes unless its surface gets made.
struct NewWindow(HWND);

impl Drop for NewWindow {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        self.hide();
        unsafe {
            // Detached first: the tree must not outlive the window it is composed into.
            let _ = self.target.SetRoot(None::<&IDCompositionVisual>);
            let _ = self.composition.Commit();
            if DestroyWindow(self.hwnd).is_err() {
                let _ = PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
        }
    }
}

fn pane_controls_visible(rect: RECT, cursor: Option<(i32, i32)>) -> bool {
    let hover = super::terminal_panel::pane_controls_hover_rect(rect);
    cursor.is_some_and(|(x, y)| {
        x >= hover.left && x < hover.right && y >= hover.top && y < hover.bottom
    })
}

fn to_gpu_rect(rect: RECT) -> Rect {
    Rect {
        left: rect.left,
        top: rect.top,
        right: rect.right,
        bottom: rect.bottom,
    }
}

fn to_gpu_view(view: PaneView) -> GpuPaneView {
    GpuPaneView {
        scrollbar: view.scrollbar,
        exited: view.exited,
        focused: view.focused,
        cursor_off: view.cursor_off,
    }
}

fn upload_design_icon_texture(
    pipeline: &mut TerminalPipeline,
    icon: crate::WindowsDesignIcon,
    size: u32,
) -> Option<TextureId> {
    let pixels = crate::design_icons::design_icon_argb_premultiplied(icon, size, Some(0xffffff))?;
    let mut bgra = Vec::with_capacity(pixels.len() * 4);
    for pixel in pixels.iter().copied() {
        bgra.extend_from_slice(&[
            pixel as u8,
            (pixel >> 8) as u8,
            (pixel >> 16) as u8,
            (pixel >> 24) as u8,
        ]);
    }
    Some(pipeline.upload_bgra_texture(size, size, &bgra, false))
}

fn upload_circle_texture(pipeline: &mut TerminalPipeline, size: u32) -> TextureId {
    let radius = size as f32 / 2.0;
    let mut bgra = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let dx = x as f32 + 0.5 - radius;
            let dy = y as f32 + 0.5 - radius;
            let coverage = (radius - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0);
            let alpha = (coverage * 255.0).round() as u8;
            bgra.extend_from_slice(&[alpha, alpha, alpha, alpha]);
        }
    }
    pipeline.upload_bgra_texture(size, size, &bgra, false)
}

/// The configured font at the current chrome scale. A point size is authored at 96 DPI, like
/// the rest of the chrome, and the grid is laid out in physical pixels.
fn ensure_fonts(cache: &mut FontsByScale) -> Result<&mut SharedFonts> {
    /// A window dragged across monitors leaves its old scales behind.
    const MAX_SCALES: usize = 4;
    static REVISION: AtomicU64 = AtomicU64::new(0);

    let config = lingxia_terminal_config::runtime::current_config();
    let generation = lingxia_terminal_config::runtime::generation();
    let points = if (4.0..=96.0).contains(&config.font.size) {
        config.font.size
    } else {
        13.0
    };
    let scale = crate::dpi::chrome_scale();
    let size = points * scale as f32;
    let key = (scale * 1000.0).round() as u32;
    let next_revision = || REVISION.fetch_add(1, Ordering::Relaxed);

    if cache.len() >= MAX_SCALES && !cache.contains_key(&key) {
        cache.clear();
    }
    match cache.entry(key) {
        Entry::Occupied(entry) => {
            let shared = entry.into_mut();
            if shared.generation != generation {
                if shared.fonts.reload(
                    &config.font.family,
                    size,
                    config.font.line_height,
                    config.font.ligatures,
                )? {
                    log::info!(
                        "terminal font: {} {points}pt x{scale}",
                        shared.fonts.family()
                    );
                }
                shared.generation = generation;
                shared.revision = next_revision();
            }
            Ok(shared)
        }
        Entry::Vacant(entry) => {
            let fonts = Fonts::new(
                &config.font.family,
                size,
                config.font.line_height,
                config.font.ligatures,
            )?;
            log::info!("terminal font: {} {points}pt x{scale}", fonts.family());
            Ok(entry.insert(SharedFonts {
                fonts,
                generation,
                revision: next_revision(),
            }))
        }
    }
}

const SURFACE_CLASS: PCWSTR = w!("LingXiaTerminalSurface");

fn create_surface_window(parent: HWND) -> Result<HWND> {
    static REGISTERED: OnceLock<bool> = OnceLock::new();
    REGISTERED.get_or_init(|| unsafe {
        let class = WNDCLASSW {
            lpfnWndProc: Some(surface_proc),
            lpszClassName: SURFACE_CLASS,
            ..Default::default()
        };
        RegisterClassW(&class) != 0
    });
    unsafe {
        CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP,
            SURFACE_CLASS,
            PCWSTR::null(),
            WS_CHILD | WS_CLIPSIBLINGS,
            0,
            0,
            1,
            1,
            Some(parent),
            None,
            None,
            None,
        )
    }
}

unsafe extern "system" fn surface_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_ERASEBKGND => LRESULT(1),
        _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
}

#[cfg(test)]
mod tests {
    use super::{SurfaceRegistry, image_id_at, pane_controls_visible};
    use crate::shell::terminal_grid::PaneView;
    use lingxia_terminal::{TerminalFrame, TerminalImagePlacement, TerminalImageSnapshot};
    use windows::Win32::Foundation::RECT;

    #[test]
    fn pane_controls_only_appear_at_the_hovered_pane_top_edge() {
        let pane = RECT {
            left: 10,
            top: 20,
            right: 110,
            bottom: 220,
        };
        assert!(!pane_controls_visible(pane, None));
        assert!(!pane_controls_visible(pane, Some((9, 20))));
        assert!(pane_controls_visible(pane, Some((10, 20))));
        assert!(pane_controls_visible(pane, Some((109, 51))));
        assert!(!pane_controls_visible(pane, Some((109, 52))));
        assert!(!pane_controls_visible(pane, Some((110, 51))));
        assert!(!pane_controls_visible(pane, Some((109, 219))));
    }

    #[test]
    fn retired_panel_rejects_late_paints_until_explicitly_reopened() {
        let mut registry = SurfaceRegistry::default();
        registry.activate("terminal");
        assert!(registry.permits_present("terminal"));

        registry.retire("terminal");
        assert!(!registry.permits_present("terminal"));

        registry.activate("terminal");
        assert!(registry.permits_present("terminal"));
    }

    #[test]
    fn image_hit_test_follows_topmost_clipped_draw() {
        let images = TerminalImageSnapshot {
            placements: vec![
                TerminalImagePlacement {
                    image_id: 1,
                    placement_id: 1,
                    line: 0,
                    col: 0,
                    columns: 4,
                    rows: 2,
                    x_offset: 0,
                    y_offset: 0,
                    source_x: 0,
                    source_y: 0,
                    source_width: 40,
                    source_height: 20,
                    z_index: 0,
                    alternate_screen: false,
                    virtual_placement: false,
                },
                TerminalImagePlacement {
                    image_id: 2,
                    placement_id: 2,
                    line: 0,
                    col: 1,
                    columns: 2,
                    rows: 2,
                    x_offset: 0,
                    y_offset: 0,
                    source_x: 0,
                    source_y: 0,
                    source_width: 20,
                    source_height: 20,
                    z_index: 1,
                    alternate_screen: false,
                    virtual_placement: false,
                },
            ],
            ..Default::default()
        };
        let rect = RECT {
            left: 100,
            top: 50,
            right: 300,
            bottom: 200,
        };
        let frame = TerminalFrame::default();
        let view = PaneView::default();

        assert_eq!(
            image_id_at(&frame, &images, view, rect, (10.0, 20.0), (119, 59)),
            Some(2)
        );
        assert_eq!(
            image_id_at(&frame, &images, view, rect, (10.0, 20.0), (109, 59)),
            Some(1)
        );
        assert_eq!(
            image_id_at(&frame, &images, view, rect, (10.0, 20.0), (149, 59)),
            None
        );
    }
}
