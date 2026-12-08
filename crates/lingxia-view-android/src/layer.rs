//! `<video>` on the CPU renderer: ExoPlayer renders into its own SurfaceView under the page,
//! which clears the picture's box down to it. No frame crosses into Rust.
use crate::player::{self, Handle};
use lingxia_view::renderer::video::Player;
use lingxia_view::scene::image::Fit;
use lingxia_view::scene::video::{Settings, Status, VideoError, VideoOp};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_LAYER: AtomicU64 = AtomicU64::new(1);

pub(crate) fn open(source: &str) -> Result<Box<dyn Player>, String> {
    if source.starts_with("lx-webview://") {
        return Err("VIDEO_UNSUPPORTED: an embedded web view needs the GPU renderer".into());
    }
    let layer = NEXT_LAYER.fetch_add(1, Ordering::Relaxed);
    Ok(Box::new(Layer {
        java: player::open_layer(source, layer)?,
        layer,
        view: [0, 0],
    }))
}

struct Layer {
    java: Handle,
    layer: u64,
    /// The picture's box last sent, in device pixels.
    view: [u32; 2],
}

impl Player for Layer {
    fn has_new(&self) -> bool {
        false
    }

    fn layer(&self) -> Option<u64> {
        Some(self.layer)
    }

    fn layer_picture(&self) -> Option<[u16; 2]> {
        player::layer_picture(&self.java)
    }

    fn apply(&mut self, settings: &Settings, previous: Option<&Settings>) {
        player::apply(&self.java, settings, previous);
    }

    fn command(&mut self, op: &VideoOp) -> Result<(), VideoError> {
        player::command(&self.java, op)
    }

    fn status(&self) -> Status {
        player::status(&self.java)
    }

    fn qualities(&self) -> Vec<String> {
        player::renditions(&self.java)
    }

    fn set_quality(&mut self, label: Option<&str>) -> Result<(), VideoError> {
        player::set_quality(&self.java, label)
    }

    fn set_view(&mut self, px: [f32; 2], fit: Fit) {
        player::viewport(&self.java, &mut self.view, px, fit);
    }
}

impl Drop for Layer {
    fn drop(&mut self) {
        player::close(&self.java);
    }
}
