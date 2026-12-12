//! The process's WebGPU adapter: the one the View renderer opened its UI device on, published
//! when that device opens. Page devices open on it.
use std::sync::Mutex;

#[derive(Clone)]
pub struct Published {
    pub instance: wgpu::Instance,
    pub adapter: wgpu::Adapter,
}

enum State {
    /// The renderer has not opened a device yet.
    Waiting,
    Open(Published),
    /// The renderer draws on the CPU or on GLES: WebGPU is Metal and Vulkan only.
    None(String),
}

static ADAPTER: Mutex<State> = Mutex::new(State::Waiting);

/// The renderer opened its UI device on `adapter`. The first published adapter stays.
pub fn publish(instance: &wgpu::Instance, adapter: &wgpu::Adapter) {
    let mut state = ADAPTER.lock().unwrap_or_else(|p| p.into_inner());
    if matches!(*state, State::Open(_)) {
        return;
    }
    *state = match adapter.get_info().backend {
        wgpu::Backend::Metal | wgpu::Backend::Vulkan => State::Open(Published {
            instance: instance.clone(),
            adapter: adapter.clone(),
        }),
        wgpu::Backend::Gl => State::None(needs("GLES")),
        backend => State::None(needs(&format!("{backend:?}"))),
    };
}

/// Why `requestAdapter()` resolves null where the View renders on `backend`.
fn needs(backend: &str) -> String {
    format!("WebGPU needs Vulkan or Metal; this device runs View on {backend}")
}

/// The renderer draws on the CPU: `requestAdapter()` resolves null.
pub fn publish_cpu() {
    publish_none(&needs("the CPU"));
}

/// The renderer draws on the CPU: `requestAdapter()` resolves null.
pub fn publish_none(why: &str) {
    let mut state = ADAPTER.lock().unwrap_or_else(|p| p.into_inner());
    if matches!(*state, State::Waiting) {
        *state = State::None(why.to_owned());
    }
}

/// The adapter, `Err` with the reason when there is none, `Ok(None)` while waiting.
pub fn published() -> Result<Option<Published>, String> {
    match &*ADAPTER.lock().unwrap_or_else(|p| p.into_inner()) {
        State::Waiting => Ok(None),
        State::Open(published) => Ok(Some(published.clone())),
        State::None(why) => Err(why.clone()),
    }
}

/// What `GPUAdapter` shows: features, limits, info.
pub fn describe(published: &Published) -> serde_json::Value {
    let info = published.adapter.get_info();
    serde_json::json!({
        "features": super::names::feature_names(super::names::page_features(&published.adapter)),
        "limits": super::names::limits_json(&super::names::adapter_limits(
            &published.adapter.limits(),
            info.backend,
        )),
        "info": info_json(&info),
    })
}

pub(crate) fn info_json(info: &wgpu::AdapterInfo) -> serde_json::Value {
    serde_json::json!({
        "vendor": super::names::vendor(info.vendor),
        "architecture": "",
        "device": "",
        "description": info.name,
        "subgroupMinSize": info.subgroup_min_size,
        "subgroupMaxSize": info.subgroup_max_size,
        "isFallbackAdapter": false,
    })
}

/// Tests: a headless adapter on this machine's GPU, published as the renderer would.
#[cfg(test)]
pub(crate) fn publish_for_tests() -> Option<Published> {
    static OPENED: std::sync::OnceLock<Option<Published>> = std::sync::OnceLock::new();
    OPENED
        .get_or_init(|| {
            let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
                backends: wgpu::Backends::METAL | wgpu::Backends::VULKAN,
                ..wgpu::InstanceDescriptor::new_without_display_handle()
            });
            let adapter = pollster::block_on(instance.request_adapter(&Default::default())).ok()?;
            publish(&instance, &adapter);
            published().ok().flatten()
        })
        .clone()
}
