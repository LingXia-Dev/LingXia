//! Web Audio for View pages: the node graph a page's `AudioContext` builds, rendered on the
//! platform's real-time audio thread and mixed into one output stream per process.
//!
//! JS edits reach the audio thread as command batches it takes with `try_lock` at each 128-frame
//! quantum; nothing on that thread blocks, logs or calls JS. Endings and interruptions come back
//! through a pump thread that posts to the page's View worker.
pub mod decode;
mod engine;
pub mod param;
pub mod render;

pub use engine::{
    Command, Engine, FocusObserver, HostNote, Opener, PannerProps, ParamOp, Render, Shared, Stream,
    engine, install_output, interrupt, set_focus_observer,
};

#[cfg(test)]
mod tests;
