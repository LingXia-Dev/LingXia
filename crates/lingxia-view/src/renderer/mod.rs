//! Backends that rasterize a shared scene.
pub(crate) mod backdrop_cache;
pub mod beneath;
pub(crate) mod canvas_raster;
pub mod change;
pub mod cpu;
pub mod glass_gate;
#[cfg(feature = "gpu")]
pub mod gpu;
pub(crate) mod paint_common;
pub mod pool;
pub mod raster;
#[cfg(feature = "gpu")]
pub mod render_thread;
pub mod sentinel;
#[cfg(feature = "gpu")]
pub mod surfaces;
mod svg_effects;
mod svg_filter;
pub(crate) mod svg_raster;
pub mod video;
pub mod window_buffers;

/// What drawing and presenting a deferred frame took, as the adapter that drew it measured.
#[derive(Clone, Debug, Default)]
pub struct DrawStats {
    /// Scene, encode, submit and present µs, the present excluding the swapchain acquire wait.
    pub gpu_us: [u64; 4],
    /// The presenter's counters for the draw: `composite`, `backdropCache`, `passes`,
    /// `videoQuads`.
    pub presenter: Option<serde_json::Value>,
}

/// A present's wall time less its swapchain acquire (`timings[0]`), which on FIFO surfaces
/// waits for vsync: the blit encode, submit and queue present are work, the wait is not.
#[cfg(any(feature = "gpu", test))]
pub(crate) fn present_work_us(wall_us: u64, timings: Option<[u64; 4]>) -> u64 {
    wall_us.saturating_sub(timings.map_or(0, |t| t[0]))
}

pub(crate) fn micros(start: std::time::Instant) -> u64 {
    start.elapsed().as_micros().min(u64::MAX as u128) as u64
}

#[cfg(all(test, feature = "gpu"))]
pub(crate) mod backdrop_tests;
#[cfg(test)]
mod composite_tests;
#[cfg(test)]
mod liquid_glass_tests;

/// Video player costs for frame metrics.
pub fn video_stats() -> serde_json::Value {
    video::stats()
}

/// Whether the active GPU backend selected a software rasterizer (e.g. Windows WARP / llvmpipe).
pub fn is_software_gpu() -> bool {
    #[cfg(feature = "gpu")]
    {
        gpu::is_software_adapter()
    }
    #[cfg(not(feature = "gpu"))]
    {
        false
    }
}

/// Whether the active GPU is one a virtual machine shares with its host (macOS guests).
pub(crate) fn is_virtual_gpu() -> bool {
    #[cfg(feature = "gpu")]
    {
        gpu::is_virtual_adapter()
    }
    #[cfg(not(feature = "gpu"))]
    {
        false
    }
}

/// Player `key`'s box is laid out `height` points tall.
pub(crate) fn video_layout(key: &str, height: f32) {
    video::lay_out(key, height);
}

/// The page's scene asks player `key` to play `source`.
pub(crate) fn video_configure(
    key: &str,
    source: Result<crate::scene::video::Media, crate::scene::video::VideoError>,
) {
    video::configure(key, source);
}

/// Player `key`'s load and state; `None` until a frame draws it.
pub(crate) fn video_status(key: &str) -> Option<(u64, crate::scene::video::Status)> {
    video::status(key)
}

/// Player `key` has a frame (or a still) to draw.
pub(crate) fn video_has_frame(key: &str) -> bool {
    video::frame_size(key).is_some()
}

/// Player `key` shows on a platform layer under the page rather than through the renderer.
pub(crate) fn video_on_layer(key: &str) -> bool {
    video::on_layer(key)
}

/// The page of video scope `scope` hid or showed.
pub(crate) fn video_hidden(scope: u64, hidden: bool) {
    video::set_hidden(scope, hidden);
}

/// Whether the page of video scope `scope` can show a video.
pub(crate) fn video_shown(scope: u64, shown: bool) {
    video::set_shown(scope, shown);
}

/// Memory runs low: hidden pages' video decoders close now.
pub(crate) fn video_release_hidden() {
    video::release_hidden();
}

/// The page of video scope `scope` closed.
pub(crate) fn video_forget(scope: u64) {
    video::forget(scope);
}

/// Drop a single player `key` (e.g. an unmounted `<webview>`).
pub(crate) fn video_forget_key(key: &str) {
    video::forget_key(key);
}

/// A handle's or Logic's command to player `key`.
pub(crate) fn video_command(
    key: &str,
    op: crate::scene::video::VideoOp,
) -> Result<(), crate::scene::video::VideoError> {
    video::command(key, op)
}
