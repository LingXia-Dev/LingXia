//! A page's WebGPU devices on the View worker: the host functions the runtime's binding calls.
//! Each device is a wgpu device of its own on the renderer's adapter, owned by this page and
//! dropped with it, its objects and memory with it.
use crate::engine::{JSContext, JSFunc};
use crate::webgpu::{adapter, names};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

/// Live devices per page (draft §6.2): a fifth `requestDevice` rejects.
pub(crate) const DEVICE_CAP: usize = 4;

pub(super) struct Device {
    pub device: wgpu::Device,
    /// The executor submits on it.
    #[allow(dead_code)]
    pub queue: wgpu::Queue,
}

#[derive(Default)]
pub(super) struct WebGpu {
    devices: HashMap<u32, Device>,
    next: u32,
    /// Devices wgpu lost on its own, with its message, until the page hears of them.
    lost: Arc<Mutex<Vec<(u32, String)>>>,
}

pub(super) type WebGpuState = Rc<RefCell<WebGpu>>;

impl WebGpu {
    pub(super) fn new() -> WebGpuState {
        Rc::new(RefCell::new(WebGpu::default()))
    }

    fn request(&mut self, request: &str) -> serde_json::Value {
        let refuse =
            |name: &str, message: String| serde_json::json!({ "error": name, "message": message });
        let published = match adapter::published() {
            Ok(Some(published)) => published,
            Ok(None) => {
                return refuse(
                    "OperationError",
                    "the GPU renderer has not opened yet".into(),
                );
            }
            Err(why) => return refuse("OperationError", why),
        };
        let Ok(request) = serde_json::from_str::<serde_json::Value>(request) else {
            return refuse("TypeError", "requestDevice: unreadable descriptor".into());
        };
        // A feature the adapter lacks rejects TypeError, as an unknown name does (L2929–2943).
        let mut features = wgpu::Features::empty();
        for name in request["features"].as_array().into_iter().flatten() {
            let name = name.as_str().unwrap_or("");
            match names::feature(name) {
                Some(flag) if published.adapter.features().contains(flag) => features |= flag,
                _ => {
                    return refuse(
                        "TypeError",
                        format!("requiredFeatures has '{name}', which this adapter does not have"),
                    );
                }
            }
        }
        let requested: Vec<(String, u64)> = request["limits"]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(name, value)| (name.clone(), value.as_u64().unwrap_or(u64::MAX)))
            .collect();
        let adapter_limits = names::adapter_limits(&published.adapter.limits());
        let limits = match names::device_limits(&adapter_limits, &requested) {
            Ok(limits) => limits,
            Err(error) => return refuse("OperationError", error.0),
        };
        if self.devices.len() >= DEVICE_CAP {
            return serde_json::json!({
                "error": "OperationError",
                "warn": true,
                "message": format!("this page has {DEVICE_CAP} live GPU devices, the most it may: destroy one in its disposer before requesting another"),
            });
        }
        let descriptor = wgpu::DeviceDescriptor {
            label: Some("LingXia page"),
            required_features: features,
            required_limits: limits.clone(),
            memory_hints: wgpu::MemoryHints::MemoryUsage,
            ..Default::default()
        };
        let (device, queue) =
            match pollster::block_on(published.adapter.request_device(&descriptor)) {
                Ok(opened) => opened,
                Err(error) => {
                    return refuse(
                        "OperationError",
                        format!("the device did not open: {error}"),
                    );
                }
            };
        self.next += 1;
        let id = self.next;
        let lost = Arc::clone(&self.lost);
        device.set_device_lost_callback(move |reason, message| {
            if reason == wgpu::DeviceLostReason::Unknown {
                lost.lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .push((id, message));
            }
        });
        self.devices.insert(id, Device { device, queue });
        serde_json::json!({
            "device": id,
            "features": names::feature_names(features),
            "limits": names::limits_json(&limits),
            "info": adapter::info_json(&published.adapter.get_info()),
        })
    }

    /// Ends device `id`: wgpu destroys it and every object of its table goes with it.
    fn destroy(&mut self, id: u32) -> bool {
        match self.devices.remove(&id) {
            Some(entry) => {
                entry.device.destroy();
                true
            }
            None => false,
        }
    }

    fn take_lost(&mut self) -> Vec<(u32, String)> {
        let lost = std::mem::take(&mut *self.lost.lock().unwrap_or_else(|p| p.into_inner()));
        lost.into_iter()
            .filter(|(id, _)| self.devices.contains_key(id))
            .collect()
    }

    pub(super) fn live(&self) -> usize {
        self.devices.len()
    }
}

pub(super) fn install(context: &JSContext, state: &WebGpuState) -> Result<(), String> {
    let global = context.global();
    let set = |name: &str, function: Result<JSFunc, rong::RongJSError>| -> Result<(), String> {
        global
            .set(name, function.map_err(|e| e.to_string())?)
            .map(|_| ())
            .map_err(|e| e.to_string())
    };
    set(
        "__lingxiaGpuAdapter",
        JSFunc::new(context, || -> String {
            match adapter::published() {
                Ok(Some(published)) => adapter::describe(&published).to_string(),
                Ok(None) => String::new(),
                Err(_) => "null".into(),
            }
        }),
    )?;
    set(
        "__lingxiaGpuAdapterWhy",
        JSFunc::new(context, || -> String {
            adapter::published().err().unwrap_or_default()
        }),
    )?;
    set(
        "__lingxiaGpuWgslFeatures",
        JSFunc::new(context, || -> String {
            match adapter::published() {
                Ok(Some(published)) => {
                    serde_json::json!(names::wgsl_features(&published.instance)).to_string()
                }
                _ => "[]".into(),
            }
        }),
    )?;
    set(
        "__lingxiaGpuPreferredFormat",
        JSFunc::new(context, || -> String {
            if cfg!(target_vendor = "apple") {
                "bgra8unorm"
            } else {
                "rgba8unorm"
            }
            .into()
        }),
    )?;
    let webgpu = Rc::clone(state);
    set(
        "__lingxiaGpuRequestDevice",
        JSFunc::new(context, move |request: String| -> String {
            webgpu.borrow_mut().request(&request).to_string()
        }),
    )?;
    let webgpu = Rc::clone(state);
    set(
        "__lingxiaGpuDestroy",
        JSFunc::new(context, move |id: f64| -> bool {
            webgpu.borrow_mut().destroy(id as u32)
        }),
    )?;
    let webgpu = Rc::clone(state);
    set(
        "__lingxiaGpuTakeLost",
        JSFunc::new(context, move || -> String {
            let lost = webgpu.borrow_mut().take_lost();
            if lost.is_empty() {
                String::new()
            } else {
                serde_json::json!(lost).to_string()
            }
        }),
    )?;
    // Dev builds reach the binding through `__lingxiaWebGPUTest` until `navigator.gpu` lands.
    if cfg!(any(test, feature = "dev")) {
        global
            .set("__lingxiaGpuTest", true)
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

impl super::ViewSession {
    /// The page's live WebGPU devices.
    pub fn webgpu_devices(&self) -> usize {
        self.webgpu.borrow().live()
    }
}
