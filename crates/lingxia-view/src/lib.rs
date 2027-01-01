//! Experimental UI language core. No page-stack or host authority dependencies.
pub(crate) mod animation;
#[cfg(feature = "audio")]
pub mod audio;
pub mod engine;
pub(crate) mod error;
pub mod hls;
pub mod interaction;
pub(crate) mod layout;
pub mod pixmap;
pub mod platform;
pub mod protocol;
pub mod renderer;
pub mod scene;
mod sealed;
pub mod semantics;
pub mod session;
pub mod svg;
#[cfg(test)]
#[path = "../tests/support/font.rs"]
pub(crate) mod test_font;
pub mod text;
pub mod theme;
mod viewport;
pub mod webgpu;

/// A JSON literal as the structured wire value it stands for.
#[cfg(test)]
pub(crate) fn test_value(json: &str) -> serde_json::Value {
    serde_json::from_str(json).expect("test JSON")
}

/// Whether this build has the GPU renderer. Without it no page shows WebGPU, and none a video but
/// through a platform layer.
pub const HAS_GPU: bool = cfg!(feature = "gpu");

pub use engine::chunks::{ChunkLoadError, ChunkLoader, set_app_chunks};
pub use error::{ProtocolError, ViewError};
pub use interaction::input_state::InputReply;
pub use layout::Renderer;
pub use scene::cost::FrameCost;
pub use scene::display::{ChromeEdge, DisplayList};
pub use scene::node::Frame;
pub use scene::slider::SliderSnapshot;
pub use scene::webview::{
    WebViewCommand, WebViewFailure, WebViewInbound, WebViewMount, WebViewNode, WebViewReport,
    WebViewStatus,
};
#[cfg(feature = "hot-swap")]
pub use session::Swapped;
pub use session::ViewSession;
pub use session::app::{ViewApp, ViewPageId, set_app_package_base};
pub use session::host::{ViewHost, ViewWorker};
pub use session::image_requests::{ImageRequest, ImageRequests, ImageSource};
pub use session::metrics::{FrameMetrics, ViewPhases};

/// The system runs low on memory: hidden pages close their video decoders now, each reopening
/// when its page shows. Call with the platform's memory warning.
pub fn memory_pressure() {
    renderer::video_release_hidden();
}
