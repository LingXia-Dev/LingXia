//! Backends that rasterize a shared scene.
pub(crate) mod canvas_raster;
pub mod cpu;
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

/// What drawing and presenting a deferred frame took, as the adapter that drew it measured.
#[derive(Clone, Debug, Default)]
pub struct DrawStats {
    /// Scene, encode, submit and present µs.
    pub gpu_us: [u64; 4],
    /// The presenter's counters for the draw: `composite`, `backdropCache`, `passes`.
    pub presenter: Option<serde_json::Value>,
}

pub(crate) fn micros(start: std::time::Instant) -> u64 {
    start.elapsed().as_micros().min(u64::MAX as u128) as u64
}

#[cfg(all(test, feature = "gpu"))]
pub(crate) mod backdrop_tests;
#[cfg(test)]
mod composite_tests;

/// Video player costs for frame metrics; null without the GPU renderer.
pub fn video_stats() -> serde_json::Value {
    #[cfg(feature = "gpu")]
    return gpu::video::stats();
    #[cfg(not(feature = "gpu"))]
    serde_json::Value::Null
}

/// Player `key`'s box is laid out `height` points tall.
pub(crate) fn video_layout(key: &str, height: f32) {
    #[cfg(feature = "gpu")]
    gpu::video::lay_out(key, height);
    #[cfg(not(feature = "gpu"))]
    let _ = (key, height);
}

/// The page's scene asks player `key` to play `source`.
pub(crate) fn video_configure(
    key: &str,
    source: Result<crate::scene::video::Source, crate::scene::video::VideoError>,
) {
    #[cfg(feature = "gpu")]
    gpu::video::configure(key, source);
    #[cfg(not(feature = "gpu"))]
    let _ = (key, source);
}

/// Player `key`'s state; `None` until a frame draws it.
pub(crate) fn video_status(key: &str) -> Option<crate::scene::video::Status> {
    #[cfg(feature = "gpu")]
    return gpu::video::status(key);
    #[cfg(not(feature = "gpu"))]
    {
        let _ = key;
        None
    }
}

/// Player `key` has a frame (or a still) to draw.
pub(crate) fn video_has_frame(key: &str) -> bool {
    #[cfg(feature = "gpu")]
    return gpu::video::frame_size(key).is_some();
    #[cfg(not(feature = "gpu"))]
    {
        let _ = key;
        false
    }
}

/// The page of video scope `scope` hid or showed.
pub(crate) fn video_hidden(scope: u64, hidden: bool) {
    #[cfg(feature = "gpu")]
    gpu::video::set_hidden(scope, hidden);
    #[cfg(not(feature = "gpu"))]
    let _ = (scope, hidden);
}

/// The page of video scope `scope` closed.
pub(crate) fn video_forget(scope: u64) {
    #[cfg(feature = "gpu")]
    gpu::video::forget(scope);
    #[cfg(not(feature = "gpu"))]
    let _ = scope;
}

/// Drop a single player `key` (e.g. an unmounted `<webview>`).
pub(crate) fn video_forget_key(key: &str) {
    #[cfg(feature = "gpu")]
    gpu::video::forget_key(key);
    #[cfg(not(feature = "gpu"))]
    let _ = key;
}

/// A handle's or Logic's command to player `key`.
pub(crate) fn video_command(
    key: &str,
    op: crate::scene::video::VideoOp,
) -> Result<(), crate::scene::video::VideoError> {
    #[cfg(feature = "gpu")]
    return gpu::video::command(key, op);
    #[cfg(not(feature = "gpu"))]
    {
        let _ = (key, op);
        Err(crate::scene::video::VideoError::new(
            "VIDEO_NO_PLAYER",
            "this renderer plays no video",
        ))
    }
}
