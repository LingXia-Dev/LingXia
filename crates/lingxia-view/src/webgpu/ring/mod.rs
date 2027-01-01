//! A WebGPU canvas's ring: slots of platform memory both the page device and the UI device wrap,
//! so a frame reaches the compositor with no copy. The page draws into one slot per task; a slot
//! is finished once the page queue has done its work, and the compositor shows the newest one.
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};

/// What a canvas slot is made of and how it is wrapped.
#[derive(Clone, Debug, PartialEq)]
pub struct SlotDesc {
    pub size: [u32; 2],
    pub format: wgpu::TextureFormat,
    /// The page's configured usage; the UI side wraps for sampling only.
    pub usage: wgpu::TextureUsages,
    /// Views the page may create (`-srgb` twins); Metal sets `PixelFormatView`, Vulkan
    /// `MUTABLE_FORMAT`.
    pub view_formats: Vec<wgpu::TextureFormat>,
}

impl SlotDesc {
    fn check_size(&self, device: &wgpu::Device) -> Result<(), RingError> {
        // The canvas and the compositor may have requested different device limits.
        let [width, height] = self.size;
        crate::viewport::within(
            "canvas texture",
            width,
            height,
            device.limits().max_texture_dimension_2d,
        )
        .map_err(RingError::Failed)
    }
}

#[derive(Debug)]
pub enum RingError {
    /// The device cannot import this memory (extension missing, format refused): the canvas
    /// presents by copy and reports `VIEW_PERF` once.
    NoImport(String),
    /// Allocation or wrapping failed: `configure` fails with a validation error naming it.
    Failed(String),
    /// The device is lost.
    Lost,
}

impl std::fmt::Display for RingError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RingError::NoImport(why) => write!(f, "this device cannot share canvas memory: {why}"),
            RingError::Failed(why) => f.write_str(why),
            RingError::Lost => f.write_str("the device is lost"),
        }
    }
}

/// The platform memory behind a WebGPU canvas's ring: one image both devices wrap, no copy.
///
/// Threads: `alloc`, `wrap_page`, `end_frame` and `release_page` run on the View worker, the page
/// device's thread. `wrap_ui` runs on the render thread that owns the UI device. Metal, Vulkan,
/// or Direct3D 12 on Windows only: a View on GLES or the CPU gives pages no WebGPU adapter. `Slot` is `Send + Sync`: it
/// crosses from the worker to the render thread inside the compositor's frame.
pub trait RingMemory: Send + Sync + 'static {
    /// One slot's platform memory (`MTLTexture`, `AHardwareBuffer`, `OH_NativeBuffer`).
    ///
    /// Drop semantics: dropping a `Slot` releases only the platform memory's reference, which any
    /// thread may do. The compositor holds an `Arc<Slot>` while it shows it, so the memory outlives
    /// a resize or a lost page device. What `wrap_page` made is released by `release_page`, never
    /// by drop.
    type Slot: Send + Sync + 'static;
    /// What `wrap_page` made beyond the texture (Vulkan: the slot's own texture when the page
    /// draws into one of another format).
    type PageBinding: Clone + Send + 'static;

    /// A new slot. View worker.
    fn alloc(&self, device: &wgpu::Device, desc: &SlotDesc) -> Result<Self::Slot, RingError>;

    /// The slot as a texture of the page device with `desc.usage` and `desc.view_formats`; resident
    /// for the ring's life. View worker.
    fn wrap_page(
        &self,
        slot: &Self::Slot,
        device: &wgpu::Device,
        desc: &SlotDesc,
    ) -> Result<(wgpu::Texture, Self::PageBinding), RingError>;

    /// Whether the page texture `wrap_page` made with `binding` is the slot's memory, not a
    /// texture of wgpu's own.
    fn foreign(&self, _binding: &Self::PageBinding) -> bool {
        true
    }

    /// The slot as a sampled texture of the UI device, imported once per slot. Render thread.
    fn wrap_ui(
        &self,
        slot: &Self::Slot,
        device: &wgpu::Device,
        desc: &SlotDesc,
    ) -> Result<wgpu::Texture, RingError>;

    /// After the page's last write to the slot in a frame, with `page` its page texture; what it
    /// submits runs before the frame counts as done. View worker.
    /// Metal: nothing. Vulkan: the copy into the slot if the page draws elsewhere, then a
    /// transition to the sampled layout the UI import assumes.
    fn end_frame(
        &self,
        slot: &Self::Slot,
        binding: &Self::PageBinding,
        page: &wgpu::Texture,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> Result<(), RingError>;

    /// Releases what `wrap_page` made, after the page texture is dropped. View worker. Called for every successful `wrap_page`, also when the device is lost.
    fn release_page(&self, slot: &Self::Slot, device: &wgpu::Device, binding: Self::PageBinding);
}

#[cfg(target_os = "windows")]
pub mod dx12;
#[cfg(target_vendor = "apple")]
pub mod metal;
#[cfg(any(target_os = "android", target_env = "ohos"))]
pub mod vulkan;

#[cfg(target_vendor = "apple")]
type Memory = metal::MetalMemory;
#[cfg(target_vendor = "apple")]
fn memory() -> Option<Memory> {
    Some(metal::MetalMemory)
}

#[cfg(any(target_os = "android", target_env = "ohos"))]
type Memory = vulkan::VulkanMemory;
#[cfg(any(target_os = "android", target_env = "ohos"))]
fn memory() -> Option<Memory> {
    Some(vulkan::VulkanMemory)
}

#[cfg(target_os = "windows")]
type Memory = dx12::Dx12Memory;
#[cfg(target_os = "windows")]
fn memory() -> Option<Memory> {
    Some(dx12::Dx12Memory)
}

/// Platforms whose ring memory is not built yet (desktop Linux).
#[cfg(not(any(
    target_vendor = "apple",
    target_os = "android",
    target_env = "ohos",
    target_os = "windows"
)))]
type Memory = Unbuilt;
#[cfg(not(any(
    target_vendor = "apple",
    target_os = "android",
    target_env = "ohos",
    target_os = "windows"
)))]
fn memory() -> Option<Memory> {
    None
}

#[cfg(not(any(
    target_vendor = "apple",
    target_os = "android",
    target_env = "ohos",
    target_os = "windows"
)))]
pub struct Unbuilt;
#[cfg(not(any(
    target_vendor = "apple",
    target_os = "android",
    target_env = "ohos",
    target_os = "windows"
)))]
impl RingMemory for Unbuilt {
    type Slot = ();
    type PageBinding = ();
    fn alloc(&self, _: &wgpu::Device, _: &SlotDesc) -> Result<(), RingError> {
        Err(RingError::Failed(
            "no canvas ring on this platform yet".into(),
        ))
    }
    fn wrap_page(
        &self,
        _: &(),
        _: &wgpu::Device,
        _: &SlotDesc,
    ) -> Result<(wgpu::Texture, ()), RingError> {
        Err(RingError::Failed(
            "no canvas ring on this platform yet".into(),
        ))
    }
    fn wrap_ui(&self, _: &(), _: &wgpu::Device, _: &SlotDesc) -> Result<wgpu::Texture, RingError> {
        Err(RingError::Failed(
            "no canvas ring on this platform yet".into(),
        ))
    }
    fn end_frame(
        &self,
        _: &(),
        _: &(),
        _: &wgpu::Texture,
        _: &wgpu::Device,
        _: &wgpu::Queue,
    ) -> Result<(), RingError> {
        Ok(())
    }
    fn release_page(&self, _: &(), _: &wgpu::Device, _: ()) {}
}

type Slot = <Memory as RingMemory>::Slot;

#[derive(Clone, Copy, Debug, PartialEq)]
enum State {
    Free,
    Drawing,
    /// Presented, its work still on the page queue, with its frame's sequence.
    InFlight(u64),
    /// Done on the page queue, with its frame's sequence.
    Finished(u64),
    /// The compositor's, with its frame's sequence.
    Shown(u64),
}

struct Entry {
    slot: Arc<Slot>,
    page: Option<(wgpu::Texture, <Memory as RingMemory>::PageBinding)>,
    /// The UI device's wrap, made at the slot's first show on that device.
    ui: Option<(wgpu::Device, wgpu::Texture)>,
    state: State,
}

/// The slot on show when its device ended or the canvas resized: it stays on show, wrapped only
/// for the compositor, until a newer frame has shown and one more after it (frozen contract §3c).
struct Kept {
    slot: Arc<Slot>,
    desc: SlotDesc,
    ui: Option<(wgpu::Device, wgpu::Texture)>,
    seq: u64,
    /// A newer frame has shown: the next one drops it, no UI frame in flight samples it then.
    retiring: bool,
}

/// Where the newest frame is.
#[derive(Clone, Copy, PartialEq)]
enum At {
    Slot(usize),
    Kept,
}

/// Slots at most: one drawing, one waiting, the one shown, and the one shown before it, which an
/// in-flight UI frame may still sample (the presenter pipelines two frames).
const SLOTS: usize = 4;

struct Inner {
    /// What configure asked for; its size is the next acquire's.
    desc: Option<SlotDesc>,
    /// What the slots there are were made as.
    slot_desc: Option<SlotDesc>,
    page_device: Option<wgpu::Device>,
    slots: Vec<Entry>,
    next_seq: u64,
    /// The slot shown before the one shown now: freed at the next show.
    previous: Option<usize>,
    /// The frame on show from slots that went with their device or size.
    kept: Option<Kept>,
    /// Bumped when the slots go: a completion of a frame of the old slots changes nothing.
    generation: u64,
    /// Buffer pixels per point: the canvas's scale. The compositor draws a buffer pixel per
    /// device pixel at the device's scale (D1).
    scale: f32,
    opaque: bool,
    /// The `TRACED_*` stages traced.
    traced: u8,
}

/// One canvas's ring, shared by its page (View worker) and its compositor player.
pub struct Ring {
    inner: Mutex<Inner>,
    memory: Memory,
}

static RINGS: LazyLock<Mutex<HashMap<String, Arc<Ring>>>> = LazyLock::new(Default::default);

/// Dev builds log each stage a canvas passes, so one that stays empty says where it stopped.
pub(crate) fn trace(what: std::fmt::Arguments) {
    if cfg!(any(test, feature = "dev")) {
        log::info!(target: "lingxia_view", "VIEW_CANVAS_TRACE {what}");
    }
}

// Stages traced once per ring.
const TRACED_SLOT: u8 = 1;
const TRACED_PRESENT: u8 = 2;
const TRACED_SHOWN: u8 = 4;

fn rings() -> std::sync::MutexGuard<'static, HashMap<String, Arc<Ring>>> {
    RINGS.lock().unwrap_or_else(|p| p.into_inner())
}

/// Canvas `canvas` of page scope `scope`: the key its ring and compositor player share.
pub fn key(scope: u64, canvas: i64) -> String {
    format!("{scope}/webgpu:{canvas}")
}

/// The ring of canvas `key`, made at its first configure; `None` where this platform has none.
pub fn ring(key: &str) -> Option<Arc<Ring>> {
    let mut rings = rings();
    if let Some(ring) = rings.get(key) {
        return Some(Arc::clone(ring));
    }
    let ring = Arc::new(Ring {
        inner: Mutex::new(Inner {
            desc: None,
            slot_desc: None,
            page_device: None,
            slots: Vec::new(),
            next_seq: 1,
            previous: None,
            kept: None,
            generation: 0,
            scale: 1.0,
            opaque: true,
            traced: 0,
        }),
        memory: memory()?,
    });
    rings.insert(key.to_owned(), Arc::clone(&ring));
    Some(ring)
}

/// The ring of canvas `key`, if it was configured.
pub fn existing(key: &str) -> Option<Arc<Ring>> {
    rings().get(key).cloned()
}

/// Drops canvas `key`'s ring: an unconfigured or ended canvas. A shown slot lives on in the
/// compositor until it takes another frame.
pub fn forget(key: &str) {
    let ring = rings().remove(key);
    if let Some(ring) = ring {
        ring.release();
    }
}

/// Drops every ring of page scope `scope`: the page closed.
pub fn forget_scope(scope: u64) {
    let prefix = format!("{scope}/");
    let gone: Vec<_> = {
        let mut rings = rings();
        let keys: Vec<_> = rings
            .keys()
            .filter(|key| key.starts_with(&prefix))
            .cloned()
            .collect();
        keys.iter().filter_map(|key| rings.remove(key)).collect()
    };
    for ring in gone {
        ring.release();
    }
}

/// `device` ended: the slots it drew go, but the frame on show stays until a replacement's
/// first frame shows or the canvas closes (frozen contract §3c).
pub fn forget_device(device: &wgpu::Device) {
    let drawn: Vec<_> = rings()
        .values()
        .filter(|ring| ring.lock().page_device.as_ref() == Some(device))
        .cloned()
        .collect();
    for ring in drawn {
        let mut inner = ring.lock();
        ring.retire_slots(&mut inner);
        inner.page_device = None;
    }
}

/// The keys of page scope `scope`'s rings, for tests.
#[cfg(test)]
pub fn keys_of(scope: u64) -> Vec<String> {
    let prefix = format!("{scope}/");
    rings()
        .keys()
        .filter(|key| key.starts_with(&prefix))
        .cloned()
        .collect()
}

/// Live rings, for stats and tests.
pub fn live() -> usize {
    rings().len()
}

impl Ring {
    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Configure: the slot format, usage and view formats, and how the canvas composites.
    /// Slots of another description go at the next acquire.
    pub fn configure(&self, desc: SlotDesc, opaque: bool) {
        let mut inner = self.lock();
        inner.opaque = opaque;
        inner.desc = Some(desc);
    }

    /// Unconfigure: no more frames until the next configure; the last one stays on show.
    pub fn unconfigure(&self) {
        self.lock().desc = None;
    }

    /// A slot to draw this task's frame into, at `size`, as a page texture; `scale` is the
    /// canvas's. Slots of another size, format or device go first.
    pub fn acquire(
        &self,
        device: &wgpu::Device,
        size: [u32; 2],
        scale: f32,
    ) -> Result<(usize, wgpu::Texture), RingError> {
        let mut inner = self.lock();
        let mut desc = inner
            .desc
            .clone()
            .ok_or_else(|| RingError::Failed("the canvas is not configured".into()))?;
        desc.size = size;
        desc.check_size(device)?;
        // A free slot; else the oldest frame finished and never shown (dropped: a newer one
        // waits), never the newest; else a new one; else, as a swap chain's acquire blocks, wait
        // for the GPU to finish a frame in flight.
        let mut waited = false;
        let index = loop {
            if inner.page_device.as_ref() != Some(device) || inner.slot_desc.as_ref() != Some(&desc)
            {
                // The frame on show stays on show until a frame of the new slots replaces it.
                self.retire_slots(&mut inner);
                inner.page_device = Some(device.clone());
                inner.slot_desc = Some(desc.clone());
            }
            let newest = Self::newest(&inner);
            let found = match inner
                .slots
                .iter()
                .position(|entry| entry.state == State::Free)
                .or_else(|| {
                    inner
                        .slots
                        .iter()
                        .enumerate()
                        .filter_map(|(index, entry)| match entry.state {
                            State::Finished(seq) if newest != Some((At::Slot(index), seq)) => {
                                Some((index, seq))
                            }
                            _ => None,
                        })
                        .min_by_key(|(_, seq)| *seq)
                        .map(|(index, _)| index)
                }) {
                Some(index) => Some(index),
                None if inner.slots.len() < SLOTS => {
                    let slot = self.memory.alloc(device, &desc)?;
                    let page = self.memory.wrap_page(&slot, device, &desc)?;
                    if inner.traced & TRACED_SLOT == 0 {
                        inner.traced |= TRACED_SLOT;
                        trace(format_args!(
                            "slot made: {}x{} {:?}",
                            desc.size[0], desc.size[1], desc.format
                        ));
                    }
                    inner.slots.push(Entry {
                        slot: Arc::new(slot),
                        page: Some(page),
                        ui: None,
                        state: State::Free,
                    });
                    Some(inner.slots.len() - 1)
                }
                None => None,
            };
            if let Some(index) = found {
                break index;
            }
            let in_flight = inner
                .slots
                .iter()
                .any(|entry| matches!(entry.state, State::InFlight(_)));
            if waited || !in_flight {
                let states: Vec<State> = inner.slots.iter().map(|entry| entry.state).collect();
                return Err(RingError::Failed(format!(
                    "every canvas slot is in use: {states:?}"
                )));
            }
            // Unlocked: the completions this poll runs take the ring's lock.
            drop(inner);
            let _ = device.poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: Some(std::time::Duration::from_millis(250)),
            });
            waited = true;
            inner = self.lock();
        };
        inner.scale = scale;
        let entry = &mut inner.slots[index];
        entry.state = State::Drawing;
        let texture = entry
            .page
            .as_ref()
            .map(|(texture, _)| texture.clone())
            .ok_or(RingError::Lost)?;
        Ok((index, texture))
    }

    /// Whether wgpu did not make the page texture of slot `index`.
    pub fn foreign(&self, index: usize) -> bool {
        self.lock()
            .slots
            .get(index)
            .and_then(|entry| entry.page.as_ref())
            .is_some_and(|(_, binding)| self.memory.foreign(binding))
    }

    /// The task drew slot `index`: once the page queue has done its work, the slot is finished.
    pub fn present(self: &Arc<Self>, index: usize, queue: &wgpu::Queue) -> Result<(), RingError> {
        let (seq, slot, opaque, device, texture, generation) = {
            let mut inner = self.lock();
            let generation = inner.generation;
            let seq = inner.next_seq;
            inner.next_seq += 1;
            let opaque = inner.opaque;
            if inner.traced & TRACED_PRESENT == 0 {
                inner.traced |= TRACED_PRESENT;
                trace(format_args!("first frame presented (frame {seq})"));
            }
            let device = inner.page_device.clone().ok_or(RingError::Lost)?;
            let entry = inner.slots.get(index).ok_or(RingError::Lost)?;
            if entry.state != State::Drawing {
                return Err(RingError::Failed("the slot was not drawn this task".into()));
            }
            let page = entry.page.clone();
            (
                seq,
                Arc::clone(&entry.slot),
                opaque,
                device,
                page,
                generation,
            )
        };
        let (texture, binding) = texture.ok_or(RingError::Lost)?;
        finish_frame(&texture, &device, queue, opaque);
        self.memory
            .end_frame(&slot, &binding, &texture, &device, queue)?;
        {
            let mut inner = self.lock();
            if inner.generation == generation
                && let Some(entry) = inner.slots.get_mut(index)
                && entry.state == State::Drawing
            {
                entry.state = State::InFlight(seq);
            }
        }
        let ring = Arc::clone(self);
        queue.on_submitted_work_done(move || {
            let mut inner = ring.lock();
            if inner.generation != generation {
                return;
            }
            if let Some(entry) = inner.slots.get_mut(index)
                && entry.state == State::InFlight(seq)
            {
                entry.state = State::Finished(seq);
            }
        });
        // The callback runs at a poll, not a submit: one now, so a frame is not held to the next.
        let _ = device.poll(wgpu::PollType::Poll);
        Ok(())
    }

    /// The task took slot `index` and presents nothing (its device ended): the slot is free.
    pub fn abandon(&self, index: usize) {
        let mut inner = self.lock();
        if let Some(entry) = inner.slots.get_mut(index)
            && entry.state == State::Drawing
        {
            entry.state = State::Free;
        }
    }

    /// The newest frame on show or ready to: where it is and its sequence.
    fn newest(inner: &Inner) -> Option<(At, u64)> {
        let slot = inner
            .slots
            .iter()
            .enumerate()
            .filter_map(|(index, entry)| match entry.state {
                State::Finished(seq) | State::Shown(seq) => Some((At::Slot(index), seq)),
                _ => None,
            })
            .max_by_key(|(_, seq)| *seq);
        match (&inner.kept, slot) {
            (Some(kept), Some((_, seq))) if kept.seq > seq => Some((At::Kept, kept.seq)),
            (Some(kept), None) => Some((At::Kept, kept.seq)),
            (_, slot) => slot,
        }
    }

    /// Whether a frame newer than `seen` is ready.
    pub fn has_new(&self, seen: u64) -> bool {
        let ready = || Self::newest(&self.lock()).is_some_and(|(_, seq)| seq > seen);
        // Only a poll tells that a frame is finished, and a page that drew its last one polls
        // no more.
        ready() || (self.poll(wgpu::PollType::Poll) && ready())
    }

    /// Waits until the page queue has done the frames presented so far, `limit` at most.
    pub fn finish(&self, limit: std::time::Duration) {
        self.poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: Some(limit),
        });
    }

    /// Polls the page device while a frame is on its queue: whether one was. The ring is not
    /// locked meanwhile, as the completions take its lock.
    fn poll(&self, how: wgpu::PollType) -> bool {
        let device = {
            let inner = self.lock();
            inner
                .slots
                .iter()
                .any(|entry| matches!(entry.state, State::InFlight(_)))
                .then(|| inner.page_device.clone())
                .flatten()
        };
        device.is_some_and(|device| {
            let _ = device.poll(how);
            true
        })
    }

    /// The canvas's scale, for the compositor's placement.
    pub fn scale(&self) -> f32 {
        self.lock().scale
    }

    /// The compositor takes the newest frame newer than `seen`: its texture on `device` (the
    /// buffer's size) and its sequence.
    pub fn take(
        &self,
        device: &wgpu::Device,
        seen: u64,
    ) -> Result<Option<(wgpu::Texture, u64)>, RingError> {
        let mut inner = self.lock();
        let Some((at, seq)) = Self::newest(&inner) else {
            return Ok(None);
        };
        if seq <= seen {
            return Ok(None);
        }
        let index = match at {
            At::Kept => {
                let kept = inner.kept.as_mut().ok_or(RingError::Lost)?;
                if kept.ui.as_ref().is_none_or(|(on, _)| on != device) {
                    kept.desc.check_size(device)?;
                    let texture = self.memory.wrap_ui(&kept.slot, device, &kept.desc)?;
                    kept.ui = Some((device.clone(), texture));
                }
                return Ok(kept.ui.as_ref().map(|(_, texture)| (texture.clone(), seq)));
            }
            At::Slot(index) => index,
        };
        let desc = inner.slot_desc.clone().ok_or(RingError::Lost)?;
        if inner.slots[index]
            .ui
            .as_ref()
            .is_none_or(|(on, _)| on != device)
        {
            let slot = Arc::clone(&inner.slots[index].slot);
            desc.check_size(device)?;
            let texture = self.memory.wrap_ui(&slot, device, &desc)?;
            inner.slots[index].ui = Some((device.clone(), texture));
        }
        if inner.traced & TRACED_SHOWN == 0 {
            inner.traced |= TRACED_SHOWN;
            trace(format_args!(
                "first frame taken by the compositor (frame {seq})"
            ));
        }
        if inner.slots[index].state != State::Shown(seq) {
            // The slot shown before last is free: no UI frame in flight samples it any more.
            if let Some(previous) = inner.previous.take()
                && previous != index
                && matches!(inner.slots[previous].state, State::Shown(_))
            {
                inner.slots[previous].state = State::Free;
            }
            inner.previous = inner
                .slots
                .iter()
                .position(|entry| matches!(entry.state, State::Shown(_)));
            inner.slots[index].state = State::Shown(seq);
            // A kept frame goes one show after a newer frame replaced it.
            if let Some(kept) = inner.kept.as_mut()
                && kept.seq < seq
            {
                if kept.retiring {
                    inner.kept = None;
                } else {
                    kept.retiring = true;
                }
            }
        }
        let texture = inner.slots[index]
            .ui
            .as_ref()
            .map(|(_, texture)| texture.clone());
        Ok(texture.map(|texture| (texture, seq)))
    }

    /// The slots go (their device ended, or the canvas resized or reconfigured): what the page
    /// device wrapped is released, and the newest finished frame is kept for the compositor.
    fn retire_slots(&self, inner: &mut Inner) {
        let device = inner.page_device.clone();
        let desc = inner.slot_desc.clone();
        let shown = inner
            .slots
            .iter()
            .enumerate()
            // The newest frame done: on show, or the one the compositor shows next.
            .filter_map(|(index, entry)| match entry.state {
                State::Shown(seq) | State::Finished(seq) => Some((index, seq)),
                _ => None,
            })
            .max_by_key(|(_, seq)| *seq);
        let slots: Vec<Entry> = std::mem::take(&mut inner.slots);
        for (index, entry) in slots.into_iter().enumerate() {
            let Entry { slot, page, ui, .. } = entry;
            if let (Some((texture, binding)), Some(device)) = (page, device.as_ref()) {
                drop(texture);
                self.memory.release_page(&slot, device, binding);
            }
            if let (Some((shown, seq)), Some(desc)) = (shown, desc.as_ref())
                && shown == index
                && inner.kept.as_ref().is_none_or(|kept| kept.seq < seq)
            {
                inner.kept = Some(Kept {
                    slot,
                    desc: desc.clone(),
                    ui,
                    seq,
                    retiring: false,
                });
            }
        }
        inner.previous = None;
        inner.slot_desc = None;
        inner.generation += 1;
    }

    fn release(&self) {
        let mut inner = self.lock();
        self.retire_slots(&mut inner);
        inner.kept = None;
        inner.page_device = None;
    }

    /// The slots' states and the kept frame, for test messages.
    #[cfg(test)]
    pub fn describe(&self) -> String {
        let inner = self.lock();
        format!(
            "{:?} kept {:?} device {} desc {}",
            inner
                .slots
                .iter()
                .map(|entry| entry.state)
                .collect::<Vec<_>>(),
            inner.kept.as_ref().map(|kept| kept.seq),
            inner.page_device.is_some(),
            inner.desc.is_some()
        )
    }

    /// Whether a frame of retired slots is still on show, for tests.
    #[cfg(test)]
    fn keeps(&self) -> bool {
        self.lock().kept.is_some()
    }

    /// Slots, for tests: how many and in which state.
    #[cfg(test)]
    fn states(&self) -> Vec<State> {
        self.lock().slots.iter().map(|entry| entry.state).collect()
    }
}

/// A frame's slot starts transparent black, as `getCurrentTexture`'s texture does (spec: its
/// contents are cleared), whatever an older frame left in it.
pub fn clear_slot(texture: &wgpu::Texture, device: &wgpu::Device, queue: &wgpu::Queue) {
    let view = texture.create_view(&Default::default());
    let mut encoder = device.create_command_encoder(&Default::default());
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("LingXia canvas clear"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: &view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                store: wgpu::StoreOp::Store,
            },
        })],
        ..Default::default()
    });
    queue.submit([encoder.finish()]);
}

/// What a slot gets after the page's frame, before it shows.
#[derive(Clone, Copy, PartialEq)]
enum Finish {
    /// `standard` tone mapping of a float canvas: each channel clamped to 1 (blend `min`)…
    ClampHigh,
    /// …and to 0 (blend `max`).
    ClampLow,
    /// An opaque canvas composites with its alpha ignored: alpha set to 1.
    Opaque,
}

/// Finishes the frame in slot `texture` on the page device, in place: no copy, one pass.
fn finish_frame(texture: &wgpu::Texture, device: &wgpu::Device, queue: &wgpu::Queue, opaque: bool) {
    let mut steps = Vec::new();
    if texture.format() == wgpu::TextureFormat::Rgba16Float {
        steps.extend([Finish::ClampHigh, Finish::ClampLow]);
    }
    if opaque {
        steps.push(Finish::Opaque);
    }
    if steps.is_empty() {
        return;
    }
    let view = texture.create_view(&Default::default());
    let mut encoder = device.create_command_encoder(&Default::default());
    {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("LingXia canvas finish"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        for step in steps {
            pass.set_pipeline(&finish_pipeline(device, texture.format(), step));
            pass.draw(0..3, 0..1);
        }
    }
    queue.submit([encoder.finish()]);
}

/// Per page device, format and step, the full-screen pipeline of a finishing step.
fn finish_pipeline(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    step: Finish,
) -> wgpu::RenderPipeline {
    type Cached = (
        wgpu::Device,
        wgpu::TextureFormat,
        Finish,
        wgpu::RenderPipeline,
    );
    static CACHE: LazyLock<Mutex<Vec<Cached>>> = LazyLock::new(Default::default);
    let mut cache = CACHE.lock().unwrap_or_else(|p| p.into_inner());
    // Pipelines of devices that are gone leave with them.
    cache.retain(|(device, ..)| device.poll(wgpu::PollType::Poll).is_ok());
    if let Some((.., pipeline)) = cache
        .iter()
        .find(|(d, f, s, _)| d == device && *f == format && *s == step)
    {
        return pipeline.clone();
    }
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("LingXia canvas finish"),
        source: wgpu::ShaderSource::Wgsl(
            "@vertex fn v(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {\n\
             let p = array(vec2f(-1.0, -1.0), vec2f(3.0, -1.0), vec2f(-1.0, 3.0));\n\
             return vec4f(p[i], 0.0, 1.0);\n}\n\
             @fragment fn one() -> @location(0) vec4f { return vec4f(1.0); }\n\
             @fragment fn zero() -> @location(0) vec4f { return vec4f(0.0); }\n\
             @fragment fn opaque() -> @location(0) vec4f { return vec4f(0.0, 0.0, 0.0, 1.0); }"
                .into(),
        ),
    });
    let extreme = |operation| {
        let component = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation,
        };
        Some(wgpu::BlendState {
            color: component,
            alpha: component,
        })
    };
    let (entry, blend, write_mask) = match step {
        Finish::ClampHigh => (
            "one",
            extreme(wgpu::BlendOperation::Min),
            wgpu::ColorWrites::ALL,
        ),
        Finish::ClampLow => (
            "zero",
            extreme(wgpu::BlendOperation::Max),
            wgpu::ColorWrites::ALL,
        ),
        Finish::Opaque => ("opaque", None, wgpu::ColorWrites::ALPHA),
    };
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("LingXia canvas finish"),
        layout: None,
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("v"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some(entry),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend,
                write_mask,
            })],
        }),
        multiview_mask: None,
        cache: None,
    });
    cache.push((device.clone(), format, step, pipeline.clone()));
    pipeline
}

/// Copies `from` into `to`, the same size, by a draw: formats may differ (a BGRA or float page
/// texture into an RGBA8 slot), channels land where they belong.
#[cfg(any(test, target_os = "android", target_env = "ohos"))]
pub(crate) fn copy_frame(
    device: &wgpu::Device,
    encoder: &mut wgpu::CommandEncoder,
    from: &wgpu::Texture,
    to: &wgpu::Texture,
) {
    let pipeline = copy_pipeline(device, to.format());
    let source = from.create_view(&wgpu::TextureViewDescriptor {
        format: Some(from.format()),
        ..Default::default()
    });
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("LingXia canvas copy"),
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::TextureView(&source),
        }],
    });
    let target = to.create_view(&wgpu::TextureViewDescriptor {
        format: Some(to.format()),
        ..Default::default()
    });
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("LingXia canvas copy"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: &target,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                store: wgpu::StoreOp::Store,
            },
        })],
        ..Default::default()
    });
    pass.set_pipeline(&pipeline);
    pass.set_bind_group(0, &group, &[]);
    pass.draw(0..3, 0..1);
}

/// Per device and target format, the full-screen pipeline of `copy_frame`.
#[cfg(any(test, target_os = "android", target_env = "ohos"))]
fn copy_pipeline(device: &wgpu::Device, format: wgpu::TextureFormat) -> wgpu::RenderPipeline {
    type Cached = (wgpu::Device, wgpu::TextureFormat, wgpu::RenderPipeline);
    static CACHE: LazyLock<Mutex<Vec<Cached>>> = LazyLock::new(Default::default);
    let mut cache = CACHE.lock().unwrap_or_else(|p| p.into_inner());
    cache.retain(|(device, ..)| device.poll(wgpu::PollType::Poll).is_ok());
    if let Some((.., pipeline)) = cache.iter().find(|(d, f, _)| d == device && *f == format) {
        return pipeline.clone();
    }
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("LingXia canvas copy"),
        source: wgpu::ShaderSource::Wgsl(
            "@group(0) @binding(0) var source: texture_2d<f32>;\n\
             @vertex fn v(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {\n\
             let p = array(vec2f(-1.0, -1.0), vec2f(3.0, -1.0), vec2f(-1.0, 3.0));\n\
             return vec4f(p[i], 0.0, 1.0);\n}\n\
             @fragment fn f(@builtin(position) at: vec4f) -> @location(0) vec4f {\n\
             return textureLoad(source, vec2i(at.xy), 0);\n}"
                .into(),
        ),
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("LingXia canvas copy"),
        layout: None,
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("v"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("f"),
            compilation_options: Default::default(),
            targets: &[Some(format.into())],
        }),
        multiview_mask: None,
        cache: None,
    });
    cache.push((device.clone(), format, pipeline.clone()));
    pipeline
}

/// The compositor's player of canvas `key`: the ring's newest frame.
pub struct Player {
    key: String,
    /// The sequence of the frame this player took last.
    seen: u64,
}

pub fn open_player(key: &str) -> Result<Box<dyn crate::renderer::video::Player>, String> {
    trace(format_args!("compositor player opened for {key}"));
    Ok(Box::new(Player {
        key: key.to_owned(),
        seen: 0,
    }))
}

impl crate::renderer::video::Player for Player {
    fn has_new(&self) -> bool {
        existing(&self.key).is_some_and(|ring| ring.has_new(self.seen))
    }

    fn next_frame(
        &mut self,
        device: &wgpu::Device,
        _queue: &wgpu::Queue,
    ) -> Result<Option<(wgpu::Texture, [u16; 2])>, String> {
        let Some(ring) = existing(&self.key) else {
            return Ok(None);
        };
        let Some((texture, seq)) = ring
            .take(device, self.seen)
            .map_err(|error| error.to_string())?
        else {
            return Ok(None);
        };
        self.seen = seq;
        let size = texture.size();
        let size = [size.width, size.height].map(|px| px.min(u32::from(u16::MAX)) as u16);
        Ok(Some((texture, size)))
    }
}

#[cfg(all(test, any(target_vendor = "apple", target_os = "windows")))]
mod tests;
