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
pub mod ring;
pub mod stream;
