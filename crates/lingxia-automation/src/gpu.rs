//! GPU page automation lives in the shared lower half (`lxapp::automation::gpu`),
//! so `lx.automation` and `lxdev` reach GPU pages the same way.
pub use lxapp::automation::gpu::{
    GpuAction, GpuFuture, GpuPageAutomation, TestEnvironment, TestGlass, WebGpuRefusal,
    active_pages, refuse_webgpu, register, set_on_register, set_refuse_webgpu,
};
