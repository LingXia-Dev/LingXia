//! WebGPU for View pages: each page device is a wgpu device of its own on the adapter the UI
//! renderer chose, driven by the page's command stream.
#[cfg(feature = "gpu")]
pub mod adapter;
#[cfg(feature = "gpu")]
mod convert;
#[cfg(feature = "gpu")]
pub mod exec;
#[cfg(feature = "gpu")]
mod external_image;
// Generated from contracts/view/webgpu-stream.json; rustfmt leaves it as written.
#[rustfmt::skip]
pub mod generated;
#[cfg(feature = "gpu")]
pub(crate) mod names;
#[cfg(feature = "gpu")]
pub mod pipeline_cache;
#[cfg(feature = "gpu")]
pub mod ring;
pub mod stream;
#[cfg(feature = "gpu")]
pub(crate) mod timestamps;

/// What a test run makes WebGPU do in this process; no page code can set it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// `requestAdapter()` resolves null.
    Adapter,
    /// `requestDevice()` rejects with OperationError.
    Device,
}

static REFUSED: std::sync::Mutex<Option<Refusal>> = std::sync::Mutex::new(None);

/// A test run refuses WebGPU to every page, or (`None`) stops refusing it.
pub fn refuse(refusal: Option<Refusal>) {
    *REFUSED.lock().unwrap_or_else(|p| p.into_inner()) = refusal;
}

#[cfg_attr(not(feature = "gpu"), allow(dead_code))]
pub(crate) fn refused() -> Option<Refusal> {
    *REFUSED.lock().unwrap_or_else(|p| p.into_inner())
}

/// Why `requestAdapter()` resolved null or `requestDevice()` failed under a refusal.
#[cfg_attr(not(feature = "gpu"), allow(dead_code))]
pub(crate) const REFUSED_WHY: &str = "the test run refuses WebGPU (refuseWebGPU)";
