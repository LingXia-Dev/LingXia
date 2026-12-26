//! A page's WebGPU devices on the View worker: the host functions the runtime's binding calls.
//! Each device is a wgpu device of its own on the renderer's adapter, owned by this page and
//! dropped with it, its objects and memory with it.
use crate::engine::{JSArrayBuffer, JSContext, JSFunc, JSTypedArray, JSValue};
use crate::webgpu::exec::Exec;
use crate::webgpu::ring::trace;
use crate::webgpu::stream;
use crate::webgpu::{adapter, names};
use rong::IntoJSValue as _;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// A page's WebGPU as `page frame` reports it, by page scope, from its first device on.
#[derive(Default)]
struct Stats {
    devices: usize,
    allocated: u64,
    lost: u64,
    /// Each canvas's presents within the last [`FRAMES_KEPT`], oldest first.
    frames: HashMap<i64, std::collections::VecDeque<std::time::Instant>>,
}

static STATS: std::sync::LazyLock<Mutex<HashMap<u64, Stats>>> =
    std::sync::LazyLock::new(Default::default);
const FRAMES_KEPT: std::time::Duration = std::time::Duration::from_secs(60);

fn stats(scope: u64, update: impl FnOnce(&mut Stats)) {
    update(
        STATS
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .entry(scope)
            .or_default(),
    );
}

/// Page scope `scope`'s WebGPU over the last `window`: `{ devices, allocatedBytes, lostTotal,
/// canvases: [{ canvas, frames }] }`, `None` when it never asked for a device.
pub(crate) fn webgpu_stats(scope: u64, window: std::time::Duration) -> Option<serde_json::Value> {
    let all = STATS.lock().unwrap_or_else(|p| p.into_inner());
    let stats = all.get(&scope)?;
    let since = std::time::Instant::now().checked_sub(window);
    let mut canvases: Vec<_> = stats
        .frames
        .iter()
        .map(|(canvas, presents)| {
            let frames = presents
                .iter()
                .filter(|at| since.is_none_or(|since| **at >= since))
                .count();
            (*canvas, frames)
        })
        .collect();
    canvases.sort_unstable();
    Some(serde_json::json!({
        "devices": stats.devices,
        "allocatedBytes": stats.allocated,
        "lostTotal": stats.lost,
        "canvases": canvases
            .into_iter()
            .map(|(canvas, frames)| serde_json::json!({ "canvas": canvas, "frames": frames }))
            .collect::<Vec<_>>(),
    }))
}

/// Live devices per page (draft §6.2): a fifth `requestDevice` rejects.
pub(crate) const DEVICE_CAP: usize = 4;

/// The page's shared words (`runtime/webgpu/native.js` names them): 0 the page's pending-stream
/// bit, 1 devices with news (bit `id % 32`), 2 devices with callbacks to come.
const PENDING: u32 = 1;

pub(super) struct Device {
    pub exec: Exec,
    /// The bench's mode: flushes decode and run nothing.
    decode_only: bool,
    /// The stream's words and arena where the engine shares memory: native reads them in place.
    stream: [Option<rong::SharedBytes>; 2],
    /// Its poller thread's state, while the page waits on a callback of it.
    watch: Arc<Watch>,
}

impl Drop for Device {
    fn drop(&mut self) {
        self.watch.alive.store(false, Ordering::Release);
    }
}

/// Whether a device's poller runs, and whether the device still lives for it to wait on.
#[derive(Default)]
pub(crate) struct Watch {
    polling: AtomicBool,
    alive: AtomicBool,
}

/// A device the page waits on: a thread of its own blocks until its GPU work is done, which
/// settles maps and work-done callbacks, then wakes the page to take them.
pub(crate) struct Poller {
    pub(crate) id: u32,
    device: wgpu::Device,
    watch: Arc<Watch>,
}

impl Poller {
    /// Blocks until the device's submitted work is done. False once the device is gone.
    pub(crate) fn wait(&self) -> bool {
        if !self.watch.alive.load(Ordering::Acquire) {
            return false;
        }
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .is_ok()
            && self.watch.alive.load(Ordering::Acquire)
    }
}

pub(super) struct WebGpu {
    devices: HashMap<u32, Device>,
    next: u32,
    /// A test's refusal for this page alone.
    #[cfg(test)]
    refusal: Option<crate::webgpu::Refusal>,
    /// Devices lost natively, with the message, until the page hears of them: wgpu's own losses
    /// and streams that failed to decode.
    lost: Arc<Mutex<Vec<(u32, String)>>>,
    /// How long the last flush took to decode.
    last_decode: std::time::Duration,
    /// How many commands the last flush held, for the bench's per-call figures.
    last_commands: usize,
    /// Devices a failed flush ended, whose loss the page has still to hear.
    lost_heard: Vec<u32>,
    /// The words shared with the page, where the engine shares memory.
    words: Option<rong::SharedBytes>,
    /// The page's video scope: its canvases' rings are keyed under it.
    scope: u64,
    /// A canvas's ring was made since the page last built its scene, which adds its player.
    new_ring: bool,
    /// Canvas failures warned of: each once per page.
    warned: std::collections::HashSet<String>,
    /// The page's `ImageBitmap`s, which `copyExternalImageToTexture` reads.
    bitmaps: crate::scene::bitmap::Bitmaps,
    /// Pollers to start after the task that asked for them.
    pollers: Vec<Poller>,
    /// The page's app, whose pipeline cache its devices share.
    app: Option<String>,
}

impl Drop for WebGpu {
    fn drop(&mut self) {
        // The devices go first, keeping the frames they showed (an isolate swapped out leaves
        // them for the new one); then the rings of this scope go, the page's when it closed.
        for device in self.devices.values() {
            crate::webgpu::ring::forget_device(&device.exec.device);
        }
        crate::webgpu::ring::forget_scope(self.scope);
        STATS
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(&self.scope);
    }
}

pub(super) type WebGpuState = Rc<RefCell<WebGpu>>;

impl WebGpu {
    pub(super) fn new(scope: u64, bitmaps: &crate::scene::bitmap::Bitmaps) -> WebGpuState {
        Rc::new(RefCell::new(WebGpu {
            devices: HashMap::new(),
            next: 0,
            #[cfg(test)]
            refusal: None,
            lost: Default::default(),
            last_decode: Default::default(),
            last_commands: 0,
            lost_heard: Vec::new(),
            words: None,
            scope,
            new_ring: false,
            warned: Default::default(),
            bitmaps: Arc::clone(bitmaps),
            pollers: Vec::new(),
            app: None,
        }))
    }

    /// The page's app, named by its package: its devices share the app's pipeline cache.
    pub(super) fn set_app(&mut self, app: Option<String>) {
        self.app = app;
    }

    /// A canvas failure reaches the log once per page, whatever the page does with its error.
    fn warn_once(&mut self, message: String) {
        if self.warned.len() < 32 && self.warned.insert(message.clone()) {
            log::warn!(target: "lingxia_view", "VIEW_CANVAS: {message}");
        }
    }

    /// The refusal this page's WebGPU is under: its own in a test, else the process's.
    fn refused(&self) -> Option<crate::webgpu::Refusal> {
        #[cfg(test)]
        if self.refusal.is_some() {
            return self.refusal;
        }
        crate::webgpu::refused()
    }

    fn request(&mut self, request: &str) -> serde_json::Value {
        let refuse = |name: &str, message: String| {
            trace(format_args!("requestDevice refused: {name}: {message}"));
            serde_json::json!({ "error": name, "message": message })
        };
        if self.refused().is_some() {
            return refuse("OperationError", crate::webgpu::REFUSED_WHY.into());
        }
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
                Some(flag) if names::page_features(&published.adapter).contains(flag) => {
                    features |= flag
                }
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
        let adapter_limits = names::adapter_limits(
            &published.adapter.limits(),
            published.adapter.get_info().backend,
        );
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
        // The page does not see this one: it only lets the app's pipelines persist.
        let cached = published.adapter.features() & wgpu::Features::PIPELINE_CACHE;
        let descriptor = wgpu::DeviceDescriptor {
            label: Some("LingXia page"),
            required_features: features | cached,
            required_limits: limits.clone(),
            memory_hints: wgpu::MemoryHints::MemoryUsage,
            ..Default::default()
        };
        // With the UI device's import extensions, so canvas slots can share memory with it.
        #[cfg(any(target_os = "android", target_env = "ohos"))]
        let importing = crate::renderer::gpu::video_device(&published.adapter, &descriptor);
        #[cfg(not(any(target_os = "android", target_env = "ohos")))]
        let importing = None;
        let how = if importing.is_some() {
            "with the import extensions"
        } else {
            "without the import extensions"
        };
        let opened = match importing {
            Some(opened) => Ok(opened),
            None => pollster::block_on(published.adapter.request_device(&descriptor)),
        };
        let (device, queue) = match opened {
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
        trace(format_args!("device {id} opened {how}"));
        let pipelines = crate::webgpu::pipeline_cache::open(
            &device,
            &published.adapter.get_info(),
            self.app.as_deref(),
        );
        let lost = Arc::clone(&self.lost);
        let words = self.words.clone();
        device.set_device_lost_callback(move |reason, message| {
            if reason == wgpu::DeviceLostReason::Unknown {
                if let Some(words) = &words {
                    words
                        .u32_at(1)
                        .fetch_or(1 << (id & 31), std::sync::atomic::Ordering::Relaxed);
                }
                lost.lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .push((id, message));
            }
        });
        self.devices.insert(
            id,
            Device {
                exec: Exec::new(device, queue)
                    .with_bitmaps(Arc::clone(&self.bitmaps))
                    .with_pipeline_cache(pipelines),
                decode_only: false,
                stream: [None, None],
                watch: Arc::new(Watch {
                    polling: AtomicBool::new(false),
                    alive: AtomicBool::new(true),
                }),
            },
        );
        let devices = self.devices.len();
        stats(self.scope, |stats| stats.devices = devices);
        serde_json::json!({
            "device": id,
            "features": names::feature_names(features),
            "limits": names::limits_json(&limits),
            "info": adapter::info_json(&published.adapter.get_info()),
        })
    }

    /// Ends device `id`: wgpu destroys it and every object of its table goes with it, and the
    /// canvas rings it drew into.
    /// `lost` says the page heard it as a loss, not its own `destroy()`.
    fn destroy(&mut self, id: u32, lost: bool) -> bool {
        match self.devices.remove(&id) {
            Some(entry) => {
                crate::webgpu::ring::forget_device(&entry.exec.device);
                entry.exec.device.destroy();
                let (devices, allocated) = (self.devices.len(), self.allocated());
                stats(self.scope, |stats| {
                    stats.devices = devices;
                    stats.allocated = allocated;
                    stats.lost += u64::from(lost);
                });
                true
            }
            None => false,
        }
    }

    fn allocated(&self) -> u64 {
        self.devices
            .values()
            .map(|device| device.exec.allocated_bytes())
            .sum()
    }

    /// One flush of device `id`'s stream. A stream that does not decode is a runtime bug: the
    /// device is lost, with the reason, and the page hears it from `__lingxiaGpuTakeLost`.
    /// Answers 0, or 1 when the page has something to take.
    fn flush(&mut self, id: u32, words: &[u8], arena: &[u8]) -> f64 {
        let Some(device) = self.devices.get_mut(&id) else {
            // A device that ended natively: the page has its loss still to hear.
            let lost = self.lost.lock().unwrap_or_else(|p| p.into_inner());
            return if lost.iter().any(|(lost, _)| *lost == id) {
                1.0
            } else {
                0.0
            };
        };
        let words = stream::words_of(words);
        let started = std::time::Instant::now();
        let decoded = if device.decode_only {
            stream::decode_all(&words, arena, &mut device.exec.ids)
        } else {
            // wgpu panics where it should report (a misuse the executor missed): that loses the
            // device, never the page.
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                device.exec.run(&words, arena)
            }))
            .unwrap_or_else(|panic| {
                let message = panic
                    .downcast_ref::<String>()
                    .cloned()
                    .or_else(|| panic.downcast_ref::<&str>().map(|s| (*s).to_owned()))
                    .unwrap_or_default();
                Err(stream::StreamError::new(format!("wgpu failed: {message}")))
            })
        };
        self.last_decode = started.elapsed();
        self.last_commands = *decoded.as_ref().unwrap_or(&0);
        match decoded {
            Ok(_) => {
                let device = &self.devices[&id];
                // A submit already polls inside wgpu; only a waiting callback needs one per crossing.
                if device.exec.waiting() {
                    device.exec.poll();
                }
                let news = device.exec.has_news();
                self.tell();
                if news { 1.0 } else { 0.0 }
            }
            Err(error) => {
                log::warn!(target: "lingxia_view", "VIEW_WEBGPU: a command stream did not decode, so its device is lost: {error}");
                self.destroy(id, true);
                self.lost
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .push((id, format!("the command stream did not decode: {error}")));
                // Heard though the device left the table.
                self.lost_heard.push(id);
                self.mark_news(id);
                1.0
            }
        }
    }

    /// Tells the page, through the shared word, that device `id` has news to take.
    fn mark_news(&self, id: u32) {
        if let Some(words) = &self.words {
            words
                .u32_at(1)
                .fetch_or(1 << (id & 31), std::sync::atomic::Ordering::Relaxed);
        }
    }

    /// A flush of the stream native shares with device `id`: `words` and `arena` bytes of it.
    fn flush_shared(&mut self, id: u32, words: usize, arena: usize) -> f64 {
        let Some(device) = self.devices.get(&id) else {
            return self.flush(id, &[], &[]);
        };
        let [Some(word_memory), Some(arena_memory)] = &device.stream else {
            return 0.0;
        };
        let (word_memory, arena_memory) = (word_memory.clone(), arena_memory.clone());
        // SAFETY: the page is inside this call, so no script writes the memory while it is read;
        // both lengths are clamped to the memory, which the handles keep alive.
        let (words, arena) = unsafe {
            (
                std::slice::from_raw_parts(word_memory.as_ptr(), words.min(word_memory.len())),
                std::slice::from_raw_parts(arena_memory.as_ptr(), arena.min(arena_memory.len())),
            )
        };
        self.flush(id, words, arena)
    }

    /// New shared memory for device `id`'s stream (0 words, 1 arena), replacing what it had.
    fn share(
        &mut self,
        context: &JSContext,
        id: u32,
        which: usize,
        bytes: usize,
    ) -> Option<JSValue> {
        let device = self.devices.get_mut(&id)?;
        if which > 1 || bytes == 0 || bytes > 1 << 30 {
            return None;
        }
        let (buffer, shared) = JSArrayBuffer::new_shared(context, bytes).ok()?;
        device.stream[which] = Some(shared);
        Some(buffer.into_js_value(context))
    }

    fn take_lost(&mut self) -> Vec<(u32, String)> {
        let lost = std::mem::take(&mut *self.lost.lock().unwrap_or_else(|p| p.into_inner()));
        let heard = std::mem::take(&mut self.lost_heard);
        let lost: Vec<_> = lost
            .into_iter()
            .filter(|(id, _)| self.devices.contains_key(id) || heard.contains(id))
            .collect();
        if let Some(words) = &self.words {
            let bits = lost
                .iter()
                .fold(0u32, |bits, (id, _)| bits | 1 << (id & 31));
            words
                .u32_at(1)
                .fetch_and(!bits, std::sync::atomic::Ordering::Relaxed);
        }
        self.renew_news();
        lost
    }

    /// Sets the news bits again for whatever still has news after a take cleared some: ids 32
    /// apart share a bit, so a clear for one may have hidden another's.
    fn renew_news(&self) {
        let Some(words) = &self.words else {
            return;
        };
        let mut bits = self
            .devices
            .iter()
            .filter(|(_, device)| device.exec.has_news())
            .fold(0u32, |bits, (id, _)| bits | 1 << (id & 31));
        bits = self
            .lost
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .iter()
            .fold(bits, |bits, (id, _)| bits | 1 << (id & 31));
        if bits != 0 {
            words
                .u32_at(1)
                .fetch_or(bits, std::sync::atomic::Ordering::Relaxed);
        }
    }

    pub(super) fn live(&self) -> usize {
        self.devices.len()
    }

    /// The page waits on a callback of device `id`: its poller starts after this task, unless it
    /// runs already.
    fn watch(&mut self, id: u32) {
        let Some(device) = self.devices.get(&id) else {
            return;
        };
        if !device.watch.polling.swap(true, Ordering::AcqRel) {
            self.pollers.push(Poller {
                id,
                device: device.exec.device.clone(),
                watch: Arc::clone(&device.watch),
            });
        }
    }

    /// Polls every device: callbacks due (maps, work done) settle, and the shared words say which
    /// devices have news and how many still wait on a callback. Bit 1: news; bit 2: waiting.
    fn poll(&self) -> f64 {
        for device in self.devices.values() {
            device.exec.poll();
        }
        self.tell()
    }

    /// Writes the shared words: news bits for devices with something to take, and how many
    /// devices wait on a callback. Answers what `poll` answers.
    fn tell(&self) -> f64 {
        let (mut news, mut waiting) = (0u32, 0u32);
        for (id, device) in &self.devices {
            if device.exec.has_news() {
                news |= 1 << (id & 31);
            }
            if device.exec.waiting() {
                waiting += 1;
            }
        }
        if let Some(words) = &self.words {
            use std::sync::atomic::Ordering::Relaxed;
            words.u32_at(1).fetch_or(news, Relaxed);
            words.u32_at(2).store(waiting, Relaxed);
        }
        (u32::from(news != 0) | if waiting > 0 { 2 } else { 0 }) as f64
    }

    /// `configure` of canvas `canvas` with device `id`: the ring takes the configuration; one
    /// the device cannot draw is a validation error on it.
    fn configure(&mut self, id: u32, canvas: i64, json: &str) {
        let key = crate::webgpu::ring::key(self.scope, canvas);
        let fresh = crate::webgpu::ring::existing(&key).is_none();
        let Some(device) = self.devices.get_mut(&id) else {
            return;
        };
        let mut made = false;
        let mut failed = None;
        match device.exec.canvas_config(json) {
            Ok((desc, opaque)) => match crate::webgpu::ring::ring(&key) {
                Some(ring) => {
                    trace(format_args!(
                        "canvas {canvas} configured by device {id}: {json}"
                    ));
                    ring.configure(desc, opaque);
                    made = fresh;
                }
                None => {
                    let error = "configure: this platform has no WebGPU canvas yet";
                    failed = Some(error.to_owned());
                    device
                        .exec
                        .report(crate::webgpu::exec::GpuError::validation(error));
                }
            },
            Err(error) => {
                // An invalid configuration replaces the last one: the next texture is invalid.
                if let Some(ring) = crate::webgpu::ring::existing(&key) {
                    ring.unconfigure();
                }
                failed = Some(format!("configure {json}: {}", error.message));
                device.exec.report(error);
            }
        }
        if let Some(failed) = failed {
            self.warn_once(failed);
        }
        self.new_ring |= made;
        self.tell();
    }

    fn unconfigure(&self, canvas: i64) {
        let key = crate::webgpu::ring::key(self.scope, canvas);
        if let Some(ring) = crate::webgpu::ring::existing(&key) {
            ring.unconfigure();
        }
    }

    /// `getCurrentTexture`: a slot of canvas `canvas`'s ring at `size`, adopted by device `id` as
    /// texture `texture`. Answers the slot, or -1 when there is none (the texture is invalid,
    /// with a validation error saying why).
    fn current_texture(
        &mut self,
        id: u32,
        canvas: i64,
        texture: u32,
        size: [u32; 2],
        scale: f32,
    ) -> f64 {
        let key = crate::webgpu::ring::key(self.scope, canvas);
        let Some(device) = self.devices.get_mut(&id) else {
            return -1.0;
        };
        let acquired = crate::webgpu::ring::existing(&key)
            .ok_or_else(|| {
                crate::webgpu::ring::RingError::Failed("the canvas is not configured".into())
            })
            .and_then(|ring| {
                let (slot, wrap) = ring.acquire(&device.exec.device, size, scale)?;
                Ok((slot, wrap, ring.foreign(slot)))
            });
        let slot = match acquired {
            Ok((slot, wrap, foreign)) => {
                crate::webgpu::ring::clear_slot(&wrap, &device.exec.device, &device.exec.queue);
                if device.exec.adopt_texture(texture, wrap, foreign) {
                    slot as f64
                } else {
                    -1.0
                }
            }
            Err(error) => {
                device
                    .exec
                    .adopt_invalid(texture, "a canvas texture with no slot");
                let message = format!("getCurrentTexture: {error}");
                device
                    .exec
                    .report(crate::webgpu::exec::GpuError::validation(message.clone()));
                self.warn_once(message);
                -1.0
            }
        };
        self.tell();
        slot
    }

    /// The task that took texture `texture` of canvas `canvas` ended: the texture expires and its
    /// slot shows once the queue has done the task's work.
    fn present(&mut self, id: u32, canvas: i64, texture: u32, slot: i64) {
        let key = crate::webgpu::ring::key(self.scope, canvas);
        let Some(device) = self.devices.get_mut(&id) else {
            return;
        };
        device
            .exec
            .invalidate(texture, "a canvas texture used after its task ended");
        let Some(ring) = crate::webgpu::ring::existing(&key) else {
            return;
        };
        if slot < 0 {
            return;
        }
        let presented = ring.present(slot as usize, &device.exec.queue);
        if presented.is_ok() {
            let now = std::time::Instant::now();
            stats(self.scope, |stats| {
                let presents = stats.frames.entry(canvas).or_default();
                while presents
                    .front()
                    .is_some_and(|at| now.duration_since(*at) > FRAMES_KEPT)
                {
                    presents.pop_front();
                }
                presents.push_back(now);
            });
        }
        if let Err(error) = presented {
            ring.abandon(slot as usize);
            let message = format!("present: {error}");
            device
                .exec
                .report(crate::webgpu::exec::GpuError::validation(message.clone()));
            self.warn_once(message);
            self.tell();
        }
    }

    /// The page scope this isolate's canvases are keyed under: its renderer's, also after a hot
    /// swap moved the isolate.
    #[cfg_attr(not(feature = "hot-swap"), allow(dead_code))]
    pub(super) fn set_scope(&mut self, scope: u64) {
        self.scope = scope;
    }

    /// What device `id` settled, as JSON; its news bit clears.
    fn take(&self, id: u32) -> String {
        if let Some(words) = &self.words {
            words
                .u32_at(1)
                .fetch_and(!(1 << (id & 31)), std::sync::atomic::Ordering::Relaxed);
        }
        let taken = match self.devices.get(&id) {
            Some(device) => device.exec.take().to_string(),
            None => String::new(),
        };
        self.renew_news();
        taken
    }
}

/// Shares the page's words with `context` as a fixed global, before the runtime loads.
fn share_words(context: &JSContext) -> Result<Option<rong::SharedBytes>, String> {
    // An engine that shares no memory makes the page call instead.
    let Ok((buffer, shared)) = JSArrayBuffer::new_shared(context, 16) else {
        return Ok(None);
    };
    let view = JSTypedArray::<u32>::from_array_buffer(context, buffer, 0, Some(4))
        .map_err(|e| e.to_string())?;
    let define: JSFunc = context
        .eval(rong::Source::from_bytes(
            "(words => Object.defineProperty(globalThis, '__lingxiaGpuWords', { value: words }))",
        ))
        .map_err(|e| crate::engine::js_error(context, e))?;
    define
        .call::<_, ()>(None, (view.into_js_value(context),))
        .map_err(|e| crate::engine::js_error(context, e))?;
    Ok(Some(shared))
}

fn bytes(value: JSValue) -> Option<JSTypedArray<u8>> {
    value
        .into_object()
        .and_then(JSTypedArray::<u8>::from_object)
}

pub(super) fn install(
    context: &JSContext,
    state: &WebGpuState,
    pending: &Rc<std::cell::Cell<bool>>,
) -> Result<(), String> {
    state.borrow_mut().words = share_words(context)?;
    let global = context.global();
    let set = |name: &str, function: Result<JSFunc, rong::RongJSError>| -> Result<(), String> {
        global
            .set(name, function.map_err(|e| e.to_string())?)
            .map(|_| ())
            .map_err(|e| e.to_string())
    };
    let webgpu = Rc::clone(state);
    set(
        "__lingxiaGpuAdapter",
        JSFunc::new(context, move || -> String {
            if webgpu.borrow().refused() == Some(crate::webgpu::Refusal::Adapter) {
                trace(format_args!(
                    "requestAdapter: null: {}",
                    crate::webgpu::REFUSED_WHY
                ));
                return "null".into();
            }
            match adapter::published() {
                Ok(Some(published)) => adapter::describe(&published).to_string(),
                Ok(None) => String::new(),
                Err(why) => {
                    trace(format_args!("requestAdapter: null: {why}"));
                    "null".into()
                }
            }
        }),
    )?;
    let webgpu = Rc::clone(state);
    set(
        "__lingxiaGpuAdapterWhy",
        JSFunc::new(context, move || -> String {
            if webgpu.borrow().refused() == Some(crate::webgpu::Refusal::Adapter) {
                return crate::webgpu::REFUSED_WHY.into();
            }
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
            if cfg!(any(target_vendor = "apple", target_os = "windows")) {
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
        JSFunc::new(context, move |id: f64, lost: bool| -> bool {
            webgpu.borrow_mut().destroy(id as u32, lost)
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
    let webgpu = Rc::clone(state);
    set(
        "__lingxiaGpuFlush",
        JSFunc::new(
            context,
            move |id: f64, words: JSValue, length: f64, arena: JSValue, arena_length: f64| -> f64 {
                let (Some(words), Some(arena)) = (bytes(words), bytes(arena)) else {
                    return 0.0;
                };
                let (Some(words), Some(arena)) = (
                    words.byte_view().and_then(|w| w.get(..length as usize)),
                    arena
                        .byte_view()
                        .and_then(|a| a.get(..arena_length as usize)),
                ) else {
                    return 0.0;
                };
                webgpu.borrow_mut().flush(id as u32, words, arena)
            },
        ),
    )?;
    let webgpu = Rc::clone(state);
    set(
        "__lingxiaGpuFlushShared",
        JSFunc::new(context, move |id: f64, words: f64, arena: f64| -> f64 {
            webgpu
                .borrow_mut()
                .flush_shared(id as u32, words as usize, arena as usize)
        }),
    )?;
    let webgpu = Rc::clone(state);
    set(
        "__lingxiaGpuShared",
        JSFunc::new(
            context,
            move |cx: JSContext, id: f64, which: f64, bytes: f64| -> rong::JSResult<JSValue> {
                Ok(webgpu
                    .borrow_mut()
                    .share(&cx, id as u32, which as usize, bytes as usize)
                    .unwrap_or_else(|| JSValue::undefined(&cx)))
            },
        ),
    )?;
    let webgpu = Rc::clone(state);
    set(
        "__lingxiaGpuTake",
        JSFunc::new(context, move |id: f64| -> String {
            webgpu.borrow().take(id as u32)
        }),
    )?;
    let webgpu = Rc::clone(state);
    set(
        "__lingxiaGpuPoll",
        JSFunc::new(context, move || -> f64 { webgpu.borrow().poll() }),
    )?;
    let webgpu = Rc::clone(state);
    set(
        "__lingxiaGpuReadMapped",
        JSFunc::new(
            context,
            move |cx: JSContext, id: f64, buffer: f64, offset: f64, size: f64| {
                let webgpu = webgpu.borrow();
                let read = webgpu
                    .devices
                    .get(&(id as u32))
                    .ok_or_else(|| "the device is gone".to_owned())
                    .and_then(|device| {
                        device
                            .exec
                            .read_mapped(buffer as u32, offset as u64, size as u64)
                            .map_err(|error| error.message)
                    });
                Ok(match read {
                    Ok(bytes) => JSArrayBuffer::from_bytes_owned(&cx, bytes)?.into_js_value(&cx),
                    Err(_) => JSValue::null(&cx),
                })
            },
        ),
    )?;
    let webgpu = Rc::clone(state);
    set(
        "__lingxiaGpuLastCommands",
        JSFunc::new(context, move || -> f64 {
            webgpu.borrow().last_commands as f64
        }),
    )?;
    let webgpu = Rc::clone(state);
    set(
        "__lingxiaGpuDecodeNanos",
        JSFunc::new(context, move || -> f64 {
            webgpu.borrow().last_decode.as_nanos() as f64
        }),
    )?;
    let webgpu = Rc::clone(state);
    set(
        "__lingxiaGpuConfigure",
        JSFunc::new(context, move |id: f64, canvas: f64, json: String| {
            webgpu
                .borrow_mut()
                .configure(id as u32, canvas as i64, &json)
        }),
    )?;
    let webgpu = Rc::clone(state);
    set(
        "__lingxiaGpuUnconfigure",
        JSFunc::new(context, move |canvas: f64| {
            webgpu.borrow().unconfigure(canvas as i64)
        }),
    )?;
    let webgpu = Rc::clone(state);
    set(
        "__lingxiaGpuCanvasClosed",
        JSFunc::new(context, move |canvas: f64| {
            // The canvas left the page: its ring, and the frame it kept on show, go.
            let scope = webgpu.borrow().scope;
            let canvas = canvas as i64;
            crate::webgpu::ring::forget(&crate::webgpu::ring::key(scope, canvas));
            // Offscreen ids never repeat. Their frame histories otherwise outlive the ring.
            if canvas < 0 {
                stats(scope, |stats| {
                    stats.frames.remove(&canvas);
                });
            }
        }),
    )?;
    let webgpu = Rc::clone(state);
    set(
        "__lingxiaGpuCurrentTexture",
        JSFunc::new(
            context,
            move |id: f64, canvas: f64, texture: f64, width: f64, height: f64, scale: f64| -> f64 {
                webgpu.borrow_mut().current_texture(
                    id as u32,
                    canvas as i64,
                    texture as u32,
                    [width as u32, height as u32],
                    scale as f32,
                )
            },
        ),
    )?;
    let webgpu = Rc::clone(state);
    set(
        "__lingxiaGpuPresent",
        JSFunc::new(
            context,
            move |id: f64, canvas: f64, texture: f64, slot: f64| {
                webgpu
                    .borrow_mut()
                    .present(id as u32, canvas as i64, texture as u32, slot as i64)
            },
        ),
    )?;
    let webgpu = Rc::clone(state);
    set(
        "__lingxiaGpuWatch",
        JSFunc::new(context, move |id: f64| webgpu.borrow_mut().watch(id as u32)),
    )?;
    let pending = Rc::clone(pending);
    set(
        "__lingxiaGpuPending",
        JSFunc::new(context, move || pending.set(true)),
    )?;
    // Dev builds reach the binding through `__lingxiaWebGPUTest` until `navigator.gpu` lands.
    if cfg!(any(test, feature = "dev")) {
        global
            .set("__lingxiaGpuTest", true)
            .map_err(|e| e.to_string())?;
        set(
            "__lingxiaGpuTrace",
            JSFunc::new(context, |what: String| trace(format_args!("{what}"))),
        )?;
        let webgpu = Rc::clone(state);
        set(
            "__lingxiaGpuDecodeOnly",
            JSFunc::new(context, move |id: f64, on: bool| {
                if let Some(device) = webgpu.borrow_mut().devices.get_mut(&(id as u32)) {
                    device.decode_only = on;
                }
            }),
        )?;
        set(
            "__lingxiaGpuHeap",
            JSFunc::new(context, |cx: JSContext| -> String { heap(&cx).to_string() }),
        )?;
    }
    Ok(())
}

/// The bench's heap reading, after a collection where the engine runs one on request: the
/// engine's own heap figure where it has one (QuickJS, JSVM), else the process footprint
/// (Apple's system JavaScriptCore has no public heap figure and collects on its own).
fn heap(cx: &JSContext) -> serde_json::Value {
    let engine = if cfg!(view_engine = "jscore") {
        "jscore"
    } else if cfg!(view_engine = "jsvm") {
        "jsvm"
    } else {
        "quickjs"
    };
    let runtime = cx.runtime();
    runtime.run_gc();
    if let Some(usage) = runtime.memory_usage() {
        return serde_json::json!({ "engine": engine, "source": "engine heap", "bytes": usage.used_bytes });
    }
    serde_json::json!({ "engine": engine, "source": "process footprint", "bytes": footprint() })
}

/// The process's physical footprint, as Xcode and jetsam count it: `TASK_VM_INFO`'s
/// `phys_footprint`, on macOS and iOS alike (`proc_pid_rusage` is macOS only).
#[cfg(target_vendor = "apple")]
fn footprint() -> u64 {
    /// `task_vm_info` up to `phys_footprint` (its revision 1).
    #[repr(C)]
    #[derive(Default)]
    #[allow(dead_code)]
    struct TaskVmInfo {
        virtual_size: u64,
        region_count: i32,
        page_size: i32,
        /// resident_size … compressed_lifetime.
        sizes: [u64; 16],
        phys_footprint: u64,
    }
    const TASK_VM_INFO: libc::task_flavor_t = 22;
    let mut info = TaskVmInfo::default();
    let mut count = (std::mem::size_of::<TaskVmInfo>() / std::mem::size_of::<libc::natural_t>())
        as libc::mach_msg_type_number_t;
    // SAFETY: `info` is a `task_vm_info` prefix and `count` its size in natural_t.
    let read = unsafe {
        #[allow(deprecated)]
        libc::task_info(
            libc::mach_task_self(),
            TASK_VM_INFO,
            (&raw mut info).cast(),
            &mut count,
        )
    };
    if read == libc::KERN_SUCCESS {
        info.phys_footprint
    } else {
        0
    }
}

#[cfg(not(target_vendor = "apple"))]
fn footprint() -> u64 {
    0
}

impl super::ViewSession {
    /// After a page task: streams it filled cross now, whatever flushed them before.
    pub(super) fn webgpu_task_end(&self) -> Result<(), String> {
        // The shared word says whether a stream waits; the call is only for engines without it.
        let shared = self.webgpu.borrow().words.as_ref().is_some_and(|words| {
            words
                .u32_at(0)
                .fetch_and(!PENDING, std::sync::atomic::Ordering::Relaxed)
                & PENDING
                != 0
        });
        if self.webgpu_pending.replace(false) || shared {
            use crate::engine::Hook as _;
            self.context
                .hook::<()>("__lingxiaGpuTaskEnd")
                .map_err(|e| crate::engine::js_error(&self.context, e))?;
        }
        // What the task made or freed, for `page frame`; streams flushed within it count too.
        let webgpu = self.webgpu.borrow();
        if !webgpu.devices.is_empty() {
            let allocated = webgpu.allocated();
            stats(webgpu.scope, |stats| stats.allocated = allocated);
        }
        Ok(())
    }

    /// Pollers the last task asked for, for the host to start.
    pub(crate) fn take_gpu_pollers(&self) -> Vec<Poller> {
        std::mem::take(&mut self.webgpu.borrow_mut().pollers)
    }

    /// Device `id`'s poller found its work done: the page takes what settled, as a task of it.
    /// Answers whether the page still waits on it (when not, its poller ends) and whether the
    /// callbacks left state to render.
    pub(crate) fn webgpu_wake(&self, id: u32) -> Result<(bool, bool), String> {
        // Off while the page runs: what it waits on next, in the callbacks' continuations too,
        // asks again, and this poller carries on for it.
        if let Some(device) = self.webgpu.borrow().devices.get(&id) {
            device.watch.polling.store(false, Ordering::Release);
        }
        self.execute(|| {
            self.context
                .eval::<()>(rong::Source::from_bytes(format!("__lingxiaGpuWake({id})")))
                .map_err(|e| crate::engine::js_error(&self.context, e))
        })?;
        // Asked once the task's continuations ran too.
        let changed = self.execute(|| {
            self.context
                .eval::<bool>(rong::Source::from_bytes("__lingxiaTimersChanged()"))
                .map_err(|e| crate::engine::js_error(&self.context, e))
        })?;
        let mut webgpu = self.webgpu.borrow_mut();
        let before = webgpu.pollers.len();
        webgpu.pollers.retain(|poller| poller.id != id);
        Ok((webgpu.pollers.len() != before, changed))
    }

    /// The page's live WebGPU devices.
    pub fn webgpu_devices(&self) -> usize {
        self.webgpu.borrow().live()
    }

    /// The queue of the page's only WebGPU device.
    #[cfg(test)]
    pub(crate) fn webgpu_queue(&self) -> wgpu::Queue {
        let webgpu = self.webgpu.borrow();
        let device = webgpu.devices.values().next();
        device.expect("a live device").exec.queue.clone()
    }

    /// Refuses WebGPU to this page alone, as a test run refuses it to every page.
    #[cfg(test)]
    pub(crate) fn refuse_webgpu(&self, refusal: Option<crate::webgpu::Refusal>) {
        self.webgpu.borrow_mut().refusal = refusal;
    }

    /// Whether a canvas's ring was made since the last call.
    pub(super) fn take_new_ring(&self) -> bool {
        std::mem::take(&mut self.webgpu.borrow_mut().new_ring)
    }

    /// Whether a canvas's ring waits for the scene build that shows it.
    pub(super) fn has_new_ring(&self) -> bool {
        self.webgpu.borrow().new_ring
    }
}
