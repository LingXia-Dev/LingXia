//! Runs a device's decoded commands on its wgpu device. Each command runs under the error scopes
//! the stream pushed before it; what wgpu reports goes to the innermost matching scope, or to
//! `uncapturederror`. A command naming an object this device cannot use (another device's, one
//! consumed or invalid) is a validation error the executor reports itself, never a panic.
use super::convert::*;
use super::generated::Command;
use super::stream::{self, FOREIGN, Ids, KindTable, StreamError, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// Dev builds: where a slow flush spent its time, by what it created.
#[derive(Default)]
struct FlushTiming {
    shaders: (u32, std::time::Duration),
    pipelines: (u32, std::time::Duration),
}

impl FlushTiming {
    fn add(&mut self, command: &Command<'_>, took: std::time::Duration) {
        let slot = match command {
            Command::CreateShaderModule { .. } => &mut self.shaders,
            Command::CreateRenderPipeline { .. } | Command::CreateComputePipeline { .. } => {
                &mut self.pipelines
            }
            _ => return,
        };
        slot.0 += 1;
        slot.1 += took;
    }

    fn trace(&self, count: usize, took: std::time::Duration) {
        if took >= std::time::Duration::from_millis(16) {
            super::ring::trace(format_args!(
                "flush of {count} commands took {:.1} ms: {} shader modules {:.1} ms, {} pipelines {:.1} ms",
                took.as_secs_f64() * 1e3,
                self.shaders.0,
                self.shaders.1.as_secs_f64() * 1e3,
                self.pipelines.0,
                self.pipelines.1.as_secs_f64() * 1e3,
            ));
        }
    }
}

/// A GPU error as the page hears it: its class and message.
#[derive(Clone, Debug, PartialEq)]
pub struct GpuError {
    /// `validation`, `out-of-memory` or `internal`.
    pub kind: &'static str,
    pub message: String,
}

impl GpuError {
    pub fn validation(message: impl Into<String>) -> Self {
        Self {
            kind: "validation",
            message: message.into(),
        }
    }

    fn from_wgpu(error: wgpu::Error) -> Self {
        match error {
            wgpu::Error::OutOfMemory { .. } => Self {
                kind: "out-of-memory",
                message: "out of memory".into(),
            },
            wgpu::Error::Validation { description, .. } => Self {
                kind: "validation",
                message: description,
            },
            wgpu::Error::Internal { description, .. } => Self {
                kind: "internal",
                message: description,
            },
        }
    }

    fn json(&self) -> serde_json::Value {
        serde_json::json!({ "kind": self.kind, "message": self.message })
    }
}

/// What finished since the page last asked: requests settle as page tasks.
#[derive(Debug)]
pub enum Done {
    /// `mapAsync`: `None` when mapped, else the DOMException name it rejects with.
    Map(u32, Option<&'static str>),
    Work(u32),
    /// `popErrorScope`: the error, or `Some(Err)` for an empty stack.
    Scope(u32, Result<Option<GpuError>, ()>),
    /// `*PipelineAsync`: the error that rejects it, as `GPUPipelineError` reason and message.
    Pipeline(u32, Option<(&'static str, String)>),
    Info(u32, serde_json::Value),
}

impl Done {
    fn json(&self) -> serde_json::Value {
        use serde_json::json;
        match self {
            Done::Map(request, error) => json!({ "request": request, "map": error }),
            Done::Work(request) => json!({ "request": request, "work": true }),
            Done::Scope(request, Ok(error)) => {
                json!({ "request": request, "scope": error.as_ref().map(GpuError::json) })
            }
            Done::Scope(request, Err(())) => json!({ "request": request, "scopeEmpty": true }),
            Done::Pipeline(request, error) => json!({
                "request": request,
                "pipeline": error.as_ref().map(|(reason, message)| json!({ "reason": reason, "message": message })),
            }),
            Done::Info(request, messages) => json!({ "request": request, "info": messages }),
        }
    }
}

enum Obj {
    Buffer {
        buffer: wgpu::Buffer,
        size: u64,
        /// The mapped range, set when a map lands.
        mapped: Arc<Mutex<Option<(u64, u64)>>>,
        /// A map asked and not landed.
        pending: Arc<std::sync::atomic::AtomicBool>,
        destroyed: std::sync::atomic::AtomicBool,
    },
    Texture(wgpu::Texture),
    View(wgpu::TextureView),
    Sampler(wgpu::Sampler),
    BindGroupLayout(wgpu::BindGroupLayout),
    PipelineLayout(wgpu::PipelineLayout),
    BindGroup(wgpu::BindGroup),
    Shader(wgpu::ShaderModule),
    RenderPipeline(wgpu::RenderPipeline),
    ComputePipeline(wgpu::ComputePipeline),
    /// An encoder, and whether a pass of it discards an attachment.
    Encoder(wgpu::CommandEncoder, bool),
    RenderPass(Box<wgpu::RenderPass<'static>>),
    ComputePass(Box<wgpu::ComputePass<'static>>),
    CommandBuffer(wgpu::CommandBuffer, bool),
    BundleEncoder(Box<wgpu::RenderBundleEncoder<'static>>),
    Bundle(wgpu::RenderBundle),
    /// A query set, and whether it holds timestamps.
    QuerySet(wgpu::QuerySet, bool),
    /// Created invalid, or consumed: any use is a validation error.
    Invalid(&'static str),
}

/// An error scope as the stream pushed it, beside wgpu's own.
struct Scope {
    /// Always `Some` but while a checkpoint re-pushes it.
    guard: Option<wgpu::ErrorScopeGuard>,
    filter: u32,
    /// The scope's first error once one is known: wgpu's, taken at a checkpoint, or the
    /// executor's own. Whatever the guard holds at the pop came after it.
    first: Option<GpuError>,
}

fn wgpu_filter(filter: u32) -> wgpu::ErrorFilter {
    match filter {
        0 => wgpu::ErrorFilter::Validation,
        1 => wgpu::ErrorFilter::OutOfMemory,
        _ => wgpu::ErrorFilter::Internal,
    }
}

/// Largest `writeBuffer` staged with the others; a larger one goes to wgpu as it is.
const STAGED_WRITE: u64 = 64 * 1024;

/// One ordered step in a batched queue submission.
enum BatchStep {
    Upload(std::ops::Range<usize>),
    Cmd(wgpu::CommandBuffer),
}

/// `writeBuffer`s and `submit`s accumulated within a flush: wgpu makes a staging buffer per
/// write and a Vulkan submission per submit, so batching them into one staging buffer and one
/// `queue.submit` preserves exact order while cutting copies and kernel submissions.
#[derive(Default)]
struct Writes {
    bytes: Vec<u8>,
    /// The target, its offset, and where in `bytes` the write starts and how long it is.
    copies: Vec<(wgpu::Buffer, u64, u64, u64)>,
    /// Index in `copies` where the current upload slice starts.
    upload_base: usize,
    batch: Vec<BatchStep>,
    /// Whether a pass in `batch` discards an attachment.
    discards: bool,
}

/// Dense object table matching `KindTable`'s monotonic small IDs, with a `HashMap` overflow for
/// sparse high IDs. Avoids SipHash on every render-pass command.
#[derive(Default)]
struct ObjectTable {
    dense: Vec<Option<Obj>>,
    sparse: HashMap<u32, Obj>,
    live: usize,
}

const DENSE_OBJECT_CAP: u32 = 65_536;

impl ObjectTable {
    fn get(&self, id: &u32) -> Option<&Obj> {
        let id = *id;
        if id < DENSE_OBJECT_CAP {
            self.dense.get(id as usize).and_then(Option::as_ref)
        } else {
            self.sparse.get(&id)
        }
    }

    fn get_mut(&mut self, id: &u32) -> Option<&mut Obj> {
        let id = *id;
        if id < DENSE_OBJECT_CAP {
            self.dense.get_mut(id as usize).and_then(Option::as_mut)
        } else {
            self.sparse.get_mut(&id)
        }
    }

    fn insert(&mut self, id: u32, obj: Obj) {
        if id < DENSE_OBJECT_CAP {
            let idx = id as usize;
            if idx >= self.dense.len() {
                self.dense.resize_with(idx + 1, || None);
            }
            if self.dense[idx].replace(obj).is_none() {
                self.live += 1;
            }
        } else if self.sparse.insert(id, obj).is_none() {
            self.live += 1;
        }
    }

    fn remove(&mut self, id: &u32) -> Option<Obj> {
        let id = *id;
        let removed = if id < DENSE_OBJECT_CAP {
            self.dense.get_mut(id as usize).and_then(Option::take)
        } else {
            self.sparse.remove(&id)
        };
        if removed.is_some() {
            self.live -= 1;
        }
        removed
    }

    fn extend(&mut self, iter: impl IntoIterator<Item = (u32, Obj)>) {
        for (id, obj) in iter {
            self.insert(id, obj);
        }
    }

    fn len(&self) -> usize {
        self.live
    }

    fn values(&self) -> impl Iterator<Item = &Obj> {
        self.dense
            .iter()
            .filter_map(Option::as_ref)
            .chain(self.sparse.values())
    }
}

/// Staging buffers the GPU is done with, mapped for the next upload.
type StagingPool = Arc<Mutex<Vec<wgpu::Buffer>>>;
/// The smallest staging buffer made.
const STAGING_MIN: u64 = 64 * 1024;
/// The largest staging buffer the pool keeps, and how many it keeps: a burst's peak is let go.
const STAGING_KEPT: u64 = 4 * 1024 * 1024;
const STAGING_POOL: usize = 4;

/// The ring reuses its textures. Expire every handle that can still reach a slot, including
/// commands recorded this task but submitted later. Consumed ids can be reused within the task.
#[derive(Default)]
struct CanvasFrames {
    uses: HashMap<u32, std::collections::HashSet<u32>>,
    parents: HashMap<u32, u32>,
}

impl CanvasFrames {
    fn record(&mut self, command: &Command<'_>) {
        use Command as C;
        match command {
            C::BeginRenderPass { pass, encoder, .. }
            | C::BeginComputePass { pass, encoder, .. } => {
                self.parents.insert(*pass, *encoder);
            }
            C::End { pass } | C::Drop { object: pass } => {
                self.parents.remove(pass);
            }
            _ => {}
        }
        for ids in self.uses.values_mut() {
            match command {
                C::CreateView { view, texture, .. } if ids.contains(texture) => {
                    ids.insert(*view);
                }
                C::CreateBindGroup { group, descriptor } => {
                    if descriptor
                        .get("entries")
                        .list()
                        .iter()
                        .any(|entry| ids.contains(&entry.get("resource").get("resource").id()))
                    {
                        ids.insert(*group);
                    }
                }
                C::BeginRenderPass {
                    encoder,
                    pass,
                    descriptor,
                } => {
                    let color = descriptor
                        .get("colorAttachments")
                        .list()
                        .iter()
                        .filter_map(Read::opt)
                        .any(|a| {
                            ids.contains(&a.get("view").id())
                                || a.get("resolveTarget")
                                    .opt()
                                    .is_some_and(|v| ids.contains(&v.id()))
                        });
                    if color
                        || descriptor
                            .get("depthStencilAttachment")
                            .opt()
                            .is_some_and(|a| ids.contains(&a.get("view").id()))
                    {
                        ids.extend([*encoder, *pass]);
                    }
                }
                C::SetBindGroup { pass, group, .. } if ids.contains(group) => {
                    ids.insert(*pass);
                    if let Some(parent) = self.parents.get(pass) {
                        ids.insert(*parent);
                    }
                }
                C::ExecuteBundles { pass, bundles }
                    if bundles.iter().any(|id| ids.contains(id)) =>
                {
                    ids.insert(*pass);
                    if let Some(parent) = self.parents.get(pass) {
                        ids.insert(*parent);
                    }
                }
                C::CopyBufferToTexture {
                    encoder,
                    destination,
                    ..
                }
                | C::CopyTextureToTexture {
                    encoder,
                    destination,
                    ..
                } if ids.contains(&destination.get("texture").id()) => {
                    ids.insert(*encoder);
                }
                C::CopyTextureToBuffer {
                    encoder, source, ..
                }
                | C::CopyTextureToTexture {
                    encoder, source, ..
                } if ids.contains(&source.get("texture").id()) => {
                    ids.insert(*encoder);
                }
                C::Finish {
                    encoder, buffer, ..
                }
                | C::FinishBundle {
                    encoder,
                    bundle: buffer,
                    ..
                } => {
                    if ids.remove(encoder) {
                        ids.insert(*buffer);
                    }
                }
                C::End { pass } | C::Drop { object: pass } => {
                    ids.remove(pass);
                }
                C::Submit { buffers } => {
                    for id in *buffers {
                        ids.remove(id);
                    }
                }
                _ => {}
            }
        }
    }
}

/// Async pipelines built and not yet in the object table, by id.
type Landed = Arc<Mutex<Vec<(u32, Option<Built>)>>>;

/// One page device: wgpu's device and queue, the object table, and what it reports.
pub struct Exec {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub ids: KindTable,
    objects: ObjectTable,
    frames: CanvasFrames,
    scopes: Vec<Scope>,
    uncaptured: Arc<Mutex<Vec<GpuError>>>,
    done: Arc<Mutex<Vec<Done>>>,
    /// Callbacks still to come (maps, work done): the page polls while any are.
    waiting: Arc<std::sync::atomic::AtomicUsize>,
    /// The page's `ImageBitmap`s, the sources of `copyExternalImageToTexture`.
    bitmaps: Option<crate::scene::bitmap::Bitmaps>,
    /// Async pipelines built and not yet in `objects`.
    landed: Landed,
    compiler: Option<CompilePool>,
    /// The app's pipeline cache, where the backend keeps one.
    pipelines: Option<Arc<super::pipeline_cache::Persisted>>,
    writes: Writes,
    pool: StagingPool,
    /// Where timestamp ticks are not nanoseconds, how to scale resolved ones.
    ticks: Option<Arc<super::timestamps::Ticks>>,
    /// Buffers holding a COPY_DST the page did not ask for (resolve targets under `ticks`):
    /// writes into them are checked against what the page declared.
    undeclared_copy_dst: std::collections::HashSet<u32>,
    /// Textures wgpu did not make, and their views: it loses the device when it has to clear one
    /// that a pass discarded, so a discard clears them here.
    foreign: std::collections::HashSet<u32>,
    /// By open pass, its encoder and the foreign targets it discards, to clear when it ends.
    discarded: std::collections::HashMap<u32, (u32, Vec<Discarded>)>,
}

/// A color target's view and depth slice.
type Discarded = (wgpu::TextureView, Option<u32>);

type Res<T> = Result<T, GpuError>;

/// A pass's timestamp writes, owned so the pass can borrow them past its encoder's borrow.
type PassWrites = (wgpu::QuerySet, Option<u32>, Option<u32>);

fn label<'v>(value: &'v Value) -> Option<&'v str> {
    match value {
        Value::Str(text) if !text.is_empty() => Some(text),
        _ => None,
    }
}

impl Exec {
    pub fn new(device: wgpu::Device, queue: wgpu::Queue) -> Self {
        let uncaptured = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&uncaptured);
        // Without a handler wgpu panics on an uncaptured error.
        device.on_uncaptured_error(Arc::new(move |error| {
            let mut errors = sink.lock().unwrap_or_else(|p| p.into_inner());
            // A page that errs every frame keeps a bounded list until it next hears of them.
            if errors.len() < 256 {
                errors.push(GpuError::from_wgpu(error));
            }
        }));
        let ticks = super::timestamps::Ticks::new(&device, &queue).map(Arc::new);
        Self {
            device,
            queue,
            ids: KindTable::default(),
            objects: ObjectTable::default(),
            scopes: Vec::new(),
            uncaptured,
            done: Arc::new(Mutex::new(Vec::new())),
            waiting: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
            bitmaps: None,
            landed: Arc::new(Mutex::new(Vec::new())),
            compiler: None,
            pipelines: None,
            writes: Writes::default(),
            pool: Default::default(),
            ticks,
            frames: Default::default(),
            undeclared_copy_dst: Default::default(),
            foreign: Default::default(),
            discarded: Default::default(),
        }
    }

    pub(crate) fn with_pipeline_cache(
        mut self,
        pipelines: Option<Arc<super::pipeline_cache::Persisted>>,
    ) -> Self {
        self.pipelines = pipelines;
        self
    }

    pub(crate) fn with_bitmaps(mut self, bitmaps: crate::scene::bitmap::Bitmaps) -> Self {
        self.bitmaps = Some(bitmaps);
        self
    }

    /// Decodes and runs one flush. A stream that does not decode is returned as the error that
    /// loses the device.
    pub fn run(&mut self, words: &[u32], arena: &[u8]) -> Result<usize, StreamError> {
        let landed = std::mem::take(&mut *self.landed.lock().unwrap_or_else(|p| p.into_inner()));
        self.objects.extend(landed.into_iter().map(|(id, built)| {
            (
                id,
                built.map_or(Obj::Invalid("its pipeline did not compile"), Obj::from),
            )
        }));
        let mut commands = stream::Commands::new(words, arena);
        let mut count = 0;
        let traced = cfg!(any(test, feature = "dev"));
        let mut timing = FlushTiming::default();
        let started = std::time::Instant::now();
        while let Some(command) = commands.next(&mut self.ids) {
            let command = command?;
            let at = (traced
                && matches!(
                    command,
                    Command::CreateShaderModule { .. }
                        | Command::CreateRenderPipeline { .. }
                        | Command::CreateComputePipeline { .. }
                ))
            .then(std::time::Instant::now);
            self.frames.record(&command);
            if let Err(error) = self.execute(&command) {
                self.report(error);
            }
            if let Some(at) = at {
                timing.add(&command, at.elapsed());
            }
            stream::release_consumed(&command, &mut self.ids);
            count += 1;
        }
        self.submit_writes();
        if traced {
            timing.trace(count, started.elapsed());
        }
        Ok(count)
    }

    /// Submits all batched writes and command buffers in exact order using one staging buffer
    /// and one `queue.submit`, preserving capacity for subsequent flushes.
    fn submit_writes(&mut self) {
        if self.writes.copies.len() > self.writes.upload_base {
            let range = self.writes.upload_base..self.writes.copies.len();
            self.writes.batch.push(BatchStep::Upload(range));
            self.writes.upload_base = self.writes.copies.len();
        }
        if self.writes.batch.is_empty() {
            return;
        }
        let staging = if !self.writes.bytes.is_empty() {
            let used = self.writes.bytes.len() as u64;
            let staging = self.staging(used);
            let mapped = staging.slice(..used).get_mapped_range_mut();
            if let Ok(mut view) = mapped {
                view.copy_from_slice(&self.writes.bytes);
                drop(view);
                staging.unmap();
                Some(staging)
            } else {
                None
            }
        } else {
            None
        };
        let mut to_submit = Vec::with_capacity(self.writes.batch.len());
        for step in self.writes.batch.drain(..) {
            match step {
                BatchStep::Upload(range) => {
                    if let Some(staging) = staging.as_ref() {
                        let mut encoder =
                            self.device
                                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                                    label: Some("LingXia writeBuffer"),
                                });
                        for (target, offset, at, size) in &self.writes.copies[range] {
                            encoder.copy_buffer_to_buffer(staging, *at, target, *offset, *size);
                        }
                        to_submit.push(encoder.finish());
                    }
                }
                BatchStep::Cmd(cb) => to_submit.push(cb),
            }
        }
        self.writes.bytes.clear();
        self.writes.copies.clear();
        self.writes.upload_base = 0;
        self.writes.discards = false;
        if !to_submit.is_empty() {
            self.queue.submit(to_submit);
        }
        if let Some(staging) = staging {
            self.recycle(staging);
        }
    }

    /// A mapped staging buffer of at least `size` bytes: the smallest the pool holds, else a new
    /// one sized to a power of two so later uploads fit it.
    fn staging(&mut self, size: u64) -> wgpu::Buffer {
        let take = |pool: &StagingPool| {
            let mut pool = pool.lock().unwrap_or_else(|p| p.into_inner());
            let best = (0..pool.len())
                .filter(|i| pool[*i].size() >= size)
                .min_by_key(|i| pool[*i].size())?;
            Some(pool.swap_remove(best))
        };
        if let Some(buffer) = take(&self.pool) {
            return buffer;
        }
        // Buffers whose copies finished come back through a poll.
        let _ = self.device.poll(wgpu::PollType::Poll);
        take(&self.pool).unwrap_or_else(|| {
            self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("LingXia writeBuffer staging"),
                size: size.next_power_of_two().max(STAGING_MIN),
                usage: wgpu::BufferUsages::MAP_WRITE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: true,
            })
        })
    }

    /// Maps a submitted staging buffer back into the pool once the GPU is done with it; past
    /// the pool's cap, or too large to keep, it is dropped.
    fn recycle(&self, staging: wgpu::Buffer) {
        if staging.size() > STAGING_KEPT {
            return;
        }
        let pool = Arc::clone(&self.pool);
        let kept = staging.clone();
        staging.map_async(wgpu::MapMode::Write, .., move |result| {
            let mut pool = pool.lock().unwrap_or_else(|p| p.into_inner());
            if result.is_ok() && pool.len() < STAGING_POOL {
                pool.push(kept);
            }
        });
    }

    /// An error the executor found: to the innermost validation scope, else uncaptured.
    pub fn report(&mut self, error: GpuError) {
        let filter = match error.kind {
            "validation" => 0,
            "out-of-memory" => 1,
            _ => 2,
        };
        match self.scopes.iter().rposition(|scope| scope.filter == filter) {
            Some(at) => {
                if self.scopes[at].first.is_none() {
                    // wgpu may already hold an earlier error for this scope: take it first.
                    self.checkpoint(at);
                }
                self.scopes[at].first.get_or_insert(error);
            }
            None => self
                .uncaptured
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .push(error),
        }
    }

    /// Pops wgpu's guards down to scope `at`, innermost first as wgpu requires, keeping what
    /// each caught as that scope's first error when it has none, and pushes them again.
    fn checkpoint(&mut self, at: usize) {
        self.submit_writes();
        for scope in self.scopes[at..].iter_mut().rev() {
            let caught = scope
                .guard
                .take()
                .and_then(|guard| pollster::block_on(guard.pop()));
            if scope.first.is_none() {
                scope.first = caught.map(GpuError::from_wgpu);
            }
        }
        for scope in &mut self.scopes[at..] {
            scope.guard = Some(self.device.push_error_scope(wgpu_filter(scope.filter)));
        }
    }

    pub fn has_news(&self) -> bool {
        !self
            .done
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .is_empty()
            || !self
                .uncaptured
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .is_empty()
    }

    pub fn waiting(&self) -> bool {
        self.waiting.load(std::sync::atomic::Ordering::Relaxed) > 0
    }

    /// Settled requests and uncaptured errors since the last take.
    pub fn take(&self) -> serde_json::Value {
        let done = std::mem::take(&mut *self.done.lock().unwrap_or_else(|p| p.into_inner()));
        let errors =
            std::mem::take(&mut *self.uncaptured.lock().unwrap_or_else(|p| p.into_inner()));
        serde_json::json!({
            "done": done.iter().map(Done::json).collect::<Vec<_>>(),
            "errors": errors.iter().map(GpuError::json).collect::<Vec<_>>(),
        })
    }

    pub fn poll(&self) {
        let _ = self.device.poll(wgpu::PollType::Poll);
    }

    /// `getMappedRange` of a buffer mapped for reading or writing: a copy of the range.
    pub fn read_mapped(&self, id: u32, offset: u64, size: u64) -> Res<Vec<u8>> {
        let (buffer, range) = self.mapped(id, offset, size)?;
        let _ = range;
        let view = buffer
            .slice(offset..offset + size)
            .get_mapped_range()
            .map_err(|error| GpuError::validation(format!("getMappedRange: {error}")))?;
        Ok(view.to_vec())
    }

    fn mapped(&self, id: u32, offset: u64, size: u64) -> Res<(&wgpu::Buffer, (u64, u64))> {
        let Some(Obj::Buffer { buffer, mapped, .. }) = self.objects.get(&id) else {
            return Err(GpuError::validation("the buffer is not mapped"));
        };
        let range = (*mapped.lock().unwrap_or_else(|p| p.into_inner()))
            .ok_or_else(|| GpuError::validation("the buffer is not mapped"))?;
        // wgpu panics on a range it would refuse: check what it checks first.
        if !offset.is_multiple_of(8)
            || !size.is_multiple_of(4)
            || offset < range.0
            || offset.checked_add(size).is_none_or(|end| end > range.1)
        {
            return Err(GpuError::validation(format!(
                "range {offset}+{size} is outside the mapped {}..{}",
                range.0, range.1
            )));
        }
        Ok((buffer, range))
    }

    fn obj(&self, id: u32, what: &str) -> Res<&Obj> {
        if id == FOREIGN {
            return Err(GpuError::validation(format!(
                "{what} belongs to another device"
            )));
        }
        match self.objects.get(&id) {
            Some(Obj::Invalid(why)) => {
                Err(GpuError::validation(format!("{what} is invalid: {why}")))
            }
            Some(obj) => Ok(obj),
            None => Err(GpuError::validation(format!("{what} is not live"))),
        }
    }

    fn buffer(&self, id: u32) -> Res<&wgpu::Buffer> {
        match self.obj(id, "the buffer")? {
            Obj::Buffer { buffer, .. } => Ok(buffer),
            _ => Err(GpuError::validation("not a buffer")),
        }
    }

    fn texture(&self, id: u32) -> Res<&wgpu::Texture> {
        match self.obj(id, "the texture")? {
            Obj::Texture(texture) => Ok(texture),
            _ => Err(GpuError::validation("not a texture")),
        }
    }

    fn query_set(&self, id: u32) -> Res<&wgpu::QuerySet> {
        match self.obj(id, "the query set")? {
            Obj::QuerySet(set, _) => Ok(set),
            _ => Err(GpuError::validation("not a query set")),
        }
    }

    /// A pass's `timestampWrites`: its set and the two indices.
    fn timestamp_writes(&self, d: &Value<'_>) -> Res<Option<PassWrites>> {
        d.get("timestampWrites")
            .opt()
            .map(|w| -> Res<_> {
                Ok((
                    self.query_set(w.get("querySet").id())?.clone(),
                    w.get("beginningOfPassWriteIndex").opt().map(|i| i.u32()),
                    w.get("endOfPassWriteIndex").opt().map(|i| i.u32()),
                ))
            })
            .transpose()
    }

    fn shader(&self, id: u32) -> Res<&wgpu::ShaderModule> {
        match self.obj(id, "the shader module")? {
            Obj::Shader(module) => Ok(module),
            _ => Err(GpuError::validation("not a shader module")),
        }
    }

    fn bind_group_layout(&self, id: u32) -> Res<&wgpu::BindGroupLayout> {
        match self.obj(id, "the bind group layout")? {
            Obj::BindGroupLayout(layout) => Ok(layout),
            _ => Err(GpuError::validation("not a bind group layout")),
        }
    }

    fn pipeline_layout(&self, id: u32) -> Res<Option<&wgpu::PipelineLayout>> {
        if id == 0 {
            return Ok(None);
        }
        match self.obj(id, "the pipeline layout")? {
            Obj::PipelineLayout(layout) => Ok(Some(layout)),
            _ => Err(GpuError::validation("not a pipeline layout")),
        }
    }

    /// A view or texture as an attachment or binding: a texture takes its default view.
    fn view(&self, id: u32) -> Res<std::borrow::Cow<'_, wgpu::TextureView>> {
        match self.obj(id, "the texture view")? {
            Obj::View(view) => Ok(std::borrow::Cow::Borrowed(view)),
            Obj::Texture(texture) => Ok(std::borrow::Cow::Owned(
                texture.create_view(&Default::default()),
            )),
            _ => Err(GpuError::validation("not a texture or texture view")),
        }
    }

    fn insert(&mut self, id: u32, obj: Res<Obj>) -> Res<()> {
        match obj {
            Ok(obj) => {
                self.objects.insert(id, obj);
                Ok(())
            }
            Err(error) => {
                self.objects
                    .insert(id, Obj::Invalid("its descriptor was invalid"));
                Err(error)
            }
        }
    }

    fn settle(&self, done: Done) {
        self.done
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push(done);
    }

    fn execute(&mut self, command: &Command<'_>) -> Res<()> {
        use Command as C;
        match command {
            C::CreateBuffer { buffer, descriptor } => {
                let d = descriptor;
                let size = d.get("size").u64();
                let declared = buffer_usage(d.get("usage").u32())?;
                let usage = match self.ticks {
                    Some(_) => super::timestamps::Ticks::usage(declared),
                    None => declared,
                };
                if usage == declared {
                    self.undeclared_copy_dst.remove(buffer);
                } else {
                    self.undeclared_copy_dst.insert(*buffer);
                }
                let mapped = d.get("mappedAtCreation").bool();
                let created = self.device.create_buffer(&wgpu::BufferDescriptor {
                    label: label(d.get("label")),
                    size,
                    usage,
                    mapped_at_creation: mapped,
                });
                let range = Arc::new(Mutex::new(mapped.then_some((0, size))));
                self.insert(
                    *buffer,
                    Ok(Obj::Buffer {
                        buffer: created,
                        size,
                        mapped: range,
                        pending: Default::default(),
                        destroyed: Default::default(),
                    }),
                )
            }
            C::CreateTexture {
                texture,
                descriptor,
            } => {
                let made = texture_descriptor(descriptor, |formats| {
                    let d = descriptor;
                    let size = d.get("size");
                    let desc = wgpu::TextureDescriptor {
                        label: label(d.get("label")),
                        size: extent(size),
                        mip_level_count: d.get("mipLevelCount").u32(),
                        sample_count: d.get("sampleCount").u32(),
                        dimension: texture_dimension(d.get("dimension").name()),
                        format: texture_format(d.get("format").name())?,
                        usage: texture_usage(d.get("usage").u32())?,
                        view_formats: formats,
                        texture_binding_view_dimension: d
                            .get("textureBindingViewDimension")
                            .opt()
                            .map(|value| view_dimension(value.name())),
                    };
                    let (made, foreign) =
                        crate::renderer::gpu::create_page_texture(&self.device, &desc);
                    if foreign {
                        self.foreign.insert(*texture);
                    }
                    Ok(Obj::Texture(made))
                });
                self.insert(*texture, made)
            }
            C::CreateView {
                view,
                texture,
                descriptor,
            } => {
                let made = (|| {
                    let texture = self.texture(*texture)?;
                    let d = descriptor;
                    if d.get("swizzle").str() != "rgba" {
                        return Err(GpuError::validation(
                            "swizzle needs texture-component-swizzle, which this device does not have",
                        ));
                    }
                    let usage = d.get("usage").u32();
                    let desc = wgpu::TextureViewDescriptor {
                        label: label(d.get("label")),
                        format: d
                            .get("format")
                            .opt()
                            .map(|f| texture_format(f.name()))
                            .transpose()?,
                        dimension: d.get("dimension").opt().map(|v| view_dimension(v.name())),
                        usage: (usage != 0).then(|| texture_usage(usage)).transpose()?,
                        aspect: aspect(d.get("aspect").name()),
                        base_mip_level: d.get("baseMipLevel").u32(),
                        mip_level_count: d.get("mipLevelCount").opt().map(Value::u32),
                        base_array_layer: d.get("baseArrayLayer").u32(),
                        array_layer_count: d.get("arrayLayerCount").opt().map(Value::u32),
                        ..Default::default()
                    };
                    Ok(Obj::View(texture.create_view(&desc)))
                })();
                if self.foreign.contains(texture) {
                    self.foreign.insert(*view);
                }
                self.insert(*view, made)
            }
            C::CreateSampler {
                sampler,
                descriptor,
            } => {
                let d = descriptor;
                let desc = wgpu::SamplerDescriptor {
                    label: label(d.get("label")),
                    address_mode_u: address_mode(d.get("addressModeU").name()),
                    address_mode_v: address_mode(d.get("addressModeV").name()),
                    address_mode_w: address_mode(d.get("addressModeW").name()),
                    mag_filter: filter_mode(d.get("magFilter").name()),
                    min_filter: filter_mode(d.get("minFilter").name()),
                    mipmap_filter: mipmap_filter(d.get("mipmapFilter").name()),
                    lod_min_clamp: d.get("lodMinClamp").f32(),
                    lod_max_clamp: d.get("lodMaxClamp").f32(),
                    compare: d.get("compare").opt().map(|c| compare(c.name())),
                    anisotropy_clamp: d.get("maxAnisotropy").u32().min(u16::MAX as u32) as u16,
                    border_color: None,
                };
                let made = Ok(Obj::Sampler(self.device.create_sampler(&desc)));
                self.insert(*sampler, made)
            }
            C::CreateBindGroupLayout { layout, descriptor } => {
                let made = (|| {
                    let entries = descriptor
                        .get("entries")
                        .list()
                        .iter()
                        .map(layout_entry)
                        .collect::<Res<Vec<_>>>()?;
                    Ok(Obj::BindGroupLayout(self.device.create_bind_group_layout(
                        &wgpu::BindGroupLayoutDescriptor {
                            label: label(descriptor.get("label")),
                            entries: &entries,
                        },
                    )))
                })();
                self.insert(*layout, made)
            }
            C::CreatePipelineLayout { layout, descriptor } => {
                let made = (|| {
                    let layouts = descriptor
                        .get("bindGroupLayouts")
                        .list()
                        .iter()
                        .map(|id| match id.id() {
                            0 => Ok(None),
                            id => self.bind_group_layout(id).map(Some),
                        })
                        .collect::<Res<Vec<_>>>()?;
                    Ok(Obj::PipelineLayout(self.device.create_pipeline_layout(
                        &wgpu::PipelineLayoutDescriptor {
                            label: label(descriptor.get("label")),
                            bind_group_layouts: &layouts,
                            immediate_size: 0,
                        },
                    )))
                })();
                self.insert(*layout, made)
            }
            C::CreateBindGroup { group, descriptor } => {
                let made = (|| {
                    let layout = self.bind_group_layout(descriptor.get("layout").id())?;
                    // Default views of bound textures must outlive the descriptor.
                    let mut views = Vec::new();
                    for entry in descriptor.get("entries").list() {
                        let resource = entry.get("resource");
                        if let Obj::Texture(texture) =
                            self.obj(resource.get("resource").id(), "a bound resource")?
                        {
                            views.push(Some(texture.create_view(&Default::default())));
                        } else {
                            views.push(None);
                        }
                    }
                    let mut entries = Vec::new();
                    for (entry, default_view) in descriptor.get("entries").list().iter().zip(&views)
                    {
                        let resource = entry.get("resource");
                        let id = resource.get("resource").id();
                        let bound = match (self.obj(id, "a bound resource")?, default_view) {
                            (_, Some(view)) => wgpu::BindingResource::TextureView(view),
                            (Obj::View(view), _) => wgpu::BindingResource::TextureView(view),
                            (Obj::Sampler(sampler), _) => wgpu::BindingResource::Sampler(sampler),
                            (Obj::Buffer { buffer, .. }, _) => {
                                wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                                    buffer,
                                    offset: resource.get("offset").u64(),
                                    size: resource
                                        .get("size")
                                        .opt()
                                        .and_then(|size| std::num::NonZeroU64::new(size.u64())),
                                })
                            }
                            _ => {
                                return Err(GpuError::validation(
                                    "a bound resource of the wrong kind",
                                ));
                            }
                        };
                        entries.push(wgpu::BindGroupEntry {
                            binding: entry.get("binding").u32(),
                            resource: bound,
                        });
                    }
                    Ok(Obj::BindGroup(self.device.create_bind_group(
                        &wgpu::BindGroupDescriptor {
                            label: label(descriptor.get("label")),
                            layout,
                            entries: &entries,
                        },
                    )))
                })();
                self.insert(*group, made)
            }
            C::CreateShaderModule { module, descriptor } => {
                let made = Ok(Obj::Shader(self.device.create_shader_module(
                    wgpu::ShaderModuleDescriptor {
                        label: label(descriptor.get("label")),
                        source: wgpu::ShaderSource::Wgsl(descriptor.get("code").str().into()),
                    },
                )));
                self.insert(*module, made)
            }
            C::CreateComputePipeline {
                pipeline,
                request,
                descriptor,
            } => {
                let plan = self.compute_pipeline(descriptor);
                self.pipeline(*pipeline, *request, plan)
            }
            C::CreateRenderPipeline {
                pipeline,
                request,
                descriptor,
            } => {
                let plan = self.render_pipeline(descriptor);
                self.pipeline(*pipeline, *request, plan)
            }
            C::GetBindGroupLayout {
                layout,
                pipeline,
                index,
            } => {
                let made = match self.obj(*pipeline, "the pipeline") {
                    Ok(Obj::RenderPipeline(p)) => {
                        Ok(Obj::BindGroupLayout(p.get_bind_group_layout(*index)))
                    }
                    Ok(Obj::ComputePipeline(p)) => {
                        Ok(Obj::BindGroupLayout(p.get_bind_group_layout(*index)))
                    }
                    Ok(_) => Err(GpuError::validation("not a pipeline")),
                    Err(error) => Err(error),
                };
                self.insert(*layout, made)
            }
            C::CreateCommandEncoder {
                encoder,
                descriptor,
            } => {
                let made = self
                    .device
                    .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                        label: label(descriptor.get("label")),
                    });
                let made = Ok(Obj::Encoder(made, false));
                self.insert(*encoder, made)
            }
            C::CreateRenderBundleEncoder {
                encoder,
                descriptor,
            } => {
                let made = (|| {
                    let d = descriptor;
                    let formats = d
                        .get("colorFormats")
                        .list()
                        .iter()
                        .map(|f| f.opt().map(|f| texture_format(f.name())).transpose())
                        .collect::<Res<Vec<_>>>()?;
                    let depth = d
                        .get("depthStencilFormat")
                        .opt()
                        .map(|f| -> Res<_> {
                            Ok(wgpu::RenderBundleDepthStencil {
                                format: texture_format(f.name())?,
                                depth_read_only: d.get("depthReadOnly").bool(),
                                stencil_read_only: d.get("stencilReadOnly").bool(),
                            })
                        })
                        .transpose()?;
                    Ok(Obj::BundleEncoder(Box::new(
                        self.device.create_render_bundle_encoder(
                            &wgpu::RenderBundleEncoderDescriptor {
                                label: label(d.get("label")),
                                color_formats: &formats,
                                depth_stencil: depth,
                                sample_count: d.get("sampleCount").u32(),
                                multiview: None,
                            },
                        ),
                    )))
                })();
                self.insert(*encoder, made)
            }
            C::CreateQuerySet { set, descriptor } => {
                let timestamp = descriptor.get("type").name() == "timestamp";
                let made = Ok(Obj::QuerySet(
                    self.device.create_query_set(&wgpu::QuerySetDescriptor {
                        label: label(descriptor.get("label")),
                        ty: if timestamp {
                            wgpu::QueryType::Timestamp
                        } else {
                            wgpu::QueryType::Occlusion
                        },
                        count: descriptor.get("count").u32(),
                    }),
                    timestamp,
                ));
                self.insert(*set, made)
            }
            C::Destroy { object } => {
                // Writes queued before the destroy still land.
                self.submit_writes();
                match self.obj(*object, "the object")? {
                    Obj::Buffer {
                        buffer,
                        mapped,
                        destroyed,
                        ..
                    } => {
                        *mapped.lock().unwrap_or_else(|p| p.into_inner()) = None;
                        destroyed.store(true, std::sync::atomic::Ordering::Relaxed);
                        buffer.destroy();
                    }
                    // A canvas texture belongs to the ring even after its wrapper is destroyed.
                    Obj::Texture(_) if self.frames.uses.contains_key(object) => {
                        self.invalidate(*object, "a destroyed canvas texture");
                    }
                    Obj::Texture(texture) => texture.destroy(),
                    Obj::QuerySet(set, _) => set.destroy(),
                    _ => {}
                }
                Ok(())
            }
            C::Drop { object } => {
                // An encoder or pass dropped unfinished is ended without reporting.
                if let Some(obj) = self.objects.remove(object) {
                    drop(obj);
                }
                self.discarded.remove(object);
                self.foreign.remove(object);
                Ok(())
            }
            C::MapAsync {
                buffer,
                request,
                mode,
                offset,
                size,
            } => {
                let request = *request;
                let settle = |exec: &Self, error| {
                    if request != 0 {
                        exec.settle(Done::Map(request, Some(error)));
                    }
                };
                // The map reads what the writes before it wrote.
                self.submit_writes();
                let Ok(Obj::Buffer {
                    buffer: target,
                    size: whole,
                    mapped,
                    pending,
                    ..
                }) = self.obj(*buffer, "the buffer")
                else {
                    settle(self, "OperationError");
                    return Err(GpuError::validation("mapAsync on an invalid buffer"));
                };
                // Spec L3860: a buffer mapped or mapping is a validation error (the page rejected).
                if mapped.lock().unwrap_or_else(|p| p.into_inner()).is_some()
                    || pending.load(std::sync::atomic::Ordering::Relaxed)
                {
                    settle(self, "OperationError");
                    return Err(GpuError::validation(
                        "mapAsync on a buffer already mapped or mapping",
                    ));
                }
                let mode = match mode {
                    1 => wgpu::MapMode::Read,
                    2 => wgpu::MapMode::Write,
                    _ => {
                        settle(self, "OperationError");
                        return Err(GpuError::validation(
                            "mapAsync takes exactly one of READ and WRITE",
                        ));
                    }
                };
                let size = size.unwrap_or_else(|| whole.saturating_sub(*offset));
                let end = offset.checked_add(size).filter(|end| end <= whole);
                let (Some(end), true, true) = (end, offset % 8 == 0, size % 4 == 0) else {
                    settle(self, "OperationError");
                    return Err(GpuError::validation(format!(
                        "mapAsync range {offset}+{size} is misaligned or past the buffer's {whole} bytes"
                    )));
                };
                let done = Arc::clone(&self.done);
                let waiting = Arc::clone(&self.waiting);
                let mapped = Arc::clone(mapped);
                let pending = Arc::clone(pending);
                pending.store(true, std::sync::atomic::Ordering::Relaxed);
                let start = *offset;
                waiting.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                target.map_async(mode, start..end, move |result| {
                    pending.store(false, std::sync::atomic::Ordering::Relaxed);
                    let error = match result {
                        Ok(()) => {
                            *mapped.lock().unwrap_or_else(|p| p.into_inner()) = Some((start, end));
                            None
                        }
                        Err(_) => Some("OperationError"),
                    };
                    if request != 0 {
                        done.lock()
                            .unwrap_or_else(|p| p.into_inner())
                            .push(Done::Map(request, error));
                    }
                    waiting.fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
                });
                Ok(())
            }
            C::WriteMapped {
                buffer,
                offset,
                data,
            } => {
                let (target, _) = self.mapped(*buffer, *offset, data.len() as u64)?;
                target
                    .slice(*offset..*offset + data.len() as u64)
                    .get_mapped_range_mut()
                    .map_err(|error| GpuError::validation(format!("writeMapped: {error}")))?
                    .copy_from_slice(data);
                Ok(())
            }
            C::Unmap { buffer } => {
                if let Obj::Buffer { buffer, mapped, .. } = self.obj(*buffer, "the buffer")? {
                    // A map still pending is cancelled: its callback lands as a failure.
                    *mapped.lock().unwrap_or_else(|p| p.into_inner()) = None;
                    buffer.unmap();
                }
                Ok(())
            }
            C::BeginRenderPass {
                pass,
                encoder,
                descriptor,
            } => {
                let made = self.begin_render_pass(*pass, *encoder, descriptor);
                self.insert(*pass, made)
            }
            C::BeginComputePass {
                pass,
                encoder,
                descriptor,
            } => {
                let writes = self.timestamp_writes(descriptor)?;
                let made = match self.objects.get_mut(encoder) {
                    Some(Obj::Encoder(e, _)) => Ok(Obj::ComputePass(Box::new(
                        e.begin_compute_pass(&wgpu::ComputePassDescriptor {
                            label: label(descriptor.get("label")),
                            timestamp_writes: writes.as_ref().map(|(query_set, beginning, end)| {
                                wgpu::ComputePassTimestampWrites {
                                    query_set,
                                    beginning_of_pass_write_index: *beginning,
                                    end_of_pass_write_index: *end,
                                }
                            }),
                        })
                        .forget_lifetime(),
                    ))),
                    _ => Err(GpuError::validation(
                        "beginComputePass on an invalid encoder",
                    )),
                };
                self.insert(*pass, made)
            }
            C::CopyBufferToBuffer {
                encoder,
                source,
                source_offset,
                destination,
                destination_offset,
                size,
            } => {
                self.declared_copy_dst(*destination, "copyBufferToBuffer")?;
                let src = self.buffer(*source)?.clone();
                let dst = self.buffer(*destination)?.clone();
                let size = size.unwrap_or_else(|| src.size().saturating_sub(*source_offset));
                self.encoder(*encoder)?.copy_buffer_to_buffer(
                    &src,
                    *source_offset,
                    &dst,
                    *destination_offset,
                    size,
                );
                Ok(())
            }
            C::CopyBufferToTexture {
                encoder,
                source,
                destination,
                size,
            } => {
                let src = self.buffer(source.get("buffer").id())?.clone();
                let dst = self.texture(destination.get("texture").id())?.clone();
                let layout = buffer_layout(source);
                let copy = texture_copy(destination, &dst);
                self.encoder(*encoder)?.copy_buffer_to_texture(
                    wgpu::TexelCopyBufferInfo {
                        buffer: &src,
                        layout,
                    },
                    copy,
                    extent(size),
                );
                Ok(())
            }
            C::CopyTextureToBuffer {
                encoder,
                source,
                destination,
                size,
            } => {
                self.declared_copy_dst(destination.get("buffer").id(), "copyTextureToBuffer")?;
                let src = self.texture(source.get("texture").id())?.clone();
                let dst = self.buffer(destination.get("buffer").id())?.clone();
                let copy = texture_copy(source, &src);
                self.encoder(*encoder)?.copy_texture_to_buffer(
                    copy,
                    wgpu::TexelCopyBufferInfo {
                        buffer: &dst,
                        layout: buffer_layout(destination),
                    },
                    extent(size),
                );
                Ok(())
            }
            C::CopyTextureToTexture {
                encoder,
                source,
                destination,
                size,
            } => {
                let src = self.texture(source.get("texture").id())?.clone();
                let dst = self.texture(destination.get("texture").id())?.clone();
                let (from, to) = (texture_copy(source, &src), texture_copy(destination, &dst));
                self.encoder(*encoder)?
                    .copy_texture_to_texture(from, to, extent(size));
                Ok(())
            }
            C::ClearBuffer {
                encoder,
                buffer,
                offset,
                size,
            } => {
                self.declared_copy_dst(*buffer, "clearBuffer")?;
                let target = self.buffer(*buffer)?.clone();
                self.encoder(*encoder)?
                    .clear_buffer(&target, *offset, *size);
                Ok(())
            }
            C::ResolveQuerySet {
                encoder,
                set,
                first,
                count,
                destination,
                destination_offset,
            } => {
                let timestamps = matches!(self.obj(*set, "the query set")?, Obj::QuerySet(_, true));
                let set = self.query_set(*set)?.clone();
                let dst = self.buffer(*destination)?.clone();
                let ticks = self.ticks.clone().filter(|_| timestamps);
                let device = self.device.clone();
                let encoder = self.encoder(*encoder)?;
                let range = *first..first.saturating_add(*count);
                match ticks {
                    Some(ticks) => {
                        ticks.resolve(&device, encoder, &set, range, &dst, *destination_offset)
                    }
                    None => encoder.resolve_query_set(&set, range, &dst, *destination_offset),
                }
                Ok(())
            }
            C::Finish {
                buffer,
                encoder,
                descriptor,
            } => {
                let _ = descriptor;
                // wgpu learns of a discard when it is submitted, and here decides from that what
                // the passes of this buffer have to initialize.
                if self.writes.discards {
                    self.submit_writes();
                }
                let made = match self.objects.remove(encoder) {
                    Some(Obj::Encoder(e, discards)) => Ok(Obj::CommandBuffer(e.finish(), discards)),
                    other => {
                        if let Some(other) = other {
                            self.objects.insert(*encoder, other);
                        }
                        Err(GpuError::validation(
                            "finish on an invalid or finished encoder",
                        ))
                    }
                };
                self.insert(*buffer, made)
            }
            C::PushDebugGroup { encoder, label } => {
                match self.objects.get_mut(encoder) {
                    Some(Obj::Encoder(e, _)) => e.push_debug_group(label),
                    Some(Obj::RenderPass(p)) => p.push_debug_group(label),
                    Some(Obj::ComputePass(p)) => p.push_debug_group(label),
                    Some(Obj::BundleEncoder(b)) => b.push_debug_group(label),
                    _ => return Err(GpuError::validation("pushDebugGroup on an invalid encoder")),
                }
                Ok(())
            }
            C::PopDebugGroup { encoder } => {
                match self.objects.get_mut(encoder) {
                    Some(Obj::Encoder(e, _)) => e.pop_debug_group(),
                    Some(Obj::RenderPass(p)) => p.pop_debug_group(),
                    Some(Obj::ComputePass(p)) => p.pop_debug_group(),
                    Some(Obj::BundleEncoder(b)) => b.pop_debug_group(),
                    _ => return Err(GpuError::validation("popDebugGroup on an invalid encoder")),
                }
                Ok(())
            }
            C::InsertDebugMarker { encoder, label } => {
                match self.objects.get_mut(encoder) {
                    Some(Obj::Encoder(e, _)) => e.insert_debug_marker(label),
                    Some(Obj::RenderPass(p)) => p.insert_debug_marker(label),
                    Some(Obj::ComputePass(p)) => p.insert_debug_marker(label),
                    Some(Obj::BundleEncoder(b)) => b.insert_debug_marker(label),
                    _ => {
                        return Err(GpuError::validation(
                            "insertDebugMarker on an invalid encoder",
                        ));
                    }
                }
                Ok(())
            }
            C::SetPipeline { pass, pipeline } => {
                let pipeline = match self.obj(*pipeline, "the pipeline")? {
                    Obj::RenderPipeline(p) => p.clone(),
                    _ => return Err(GpuError::validation("not a render pipeline")),
                };
                match self.render_target(*pass)? {
                    Target::Pass(p) => p.set_pipeline(&pipeline),
                    Target::Bundle(b) => b.set_pipeline(&pipeline),
                }
                Ok(())
            }
            C::SetBindGroup {
                pass,
                index,
                group,
                offsets,
            } => {
                let group = match *group {
                    0 => None,
                    id => match self.obj(id, "the bind group")? {
                        Obj::BindGroup(g) => Some(g.clone()),
                        _ => return Err(GpuError::validation("not a bind group")),
                    },
                };
                match self.objects.get_mut(pass) {
                    Some(Obj::RenderPass(p)) => p.set_bind_group(*index, group.as_ref(), offsets),
                    Some(Obj::ComputePass(p)) => p.set_bind_group(*index, group.as_ref(), offsets),
                    Some(Obj::BundleEncoder(b)) => {
                        b.set_bind_group(*index, group.as_ref(), offsets)
                    }
                    _ => {
                        return Err(GpuError::validation(
                            "setBindGroup on an ended or invalid pass",
                        ));
                    }
                }
                Ok(())
            }
            C::SetVertexBuffer {
                pass,
                slot,
                buffer,
                offset,
                size,
            } => {
                if *buffer == 0 {
                    // Unbinding a slot: wgpu keeps a slot until it is set again; nothing to do.
                    return Ok(());
                }
                let buffer = self.buffer(*buffer)?.clone();
                let slice = match size {
                    Some(size) => buffer.slice(*offset..offset.saturating_add(*size)),
                    None => buffer.slice(*offset..),
                };
                match self.render_target(*pass)? {
                    Target::Pass(p) => p.set_vertex_buffer(*slot, slice),
                    Target::Bundle(b) => b.set_vertex_buffer(*slot, slice),
                }
                Ok(())
            }
            C::SetIndexBuffer {
                pass,
                buffer,
                format,
                offset,
                size,
            } => {
                let buffer = self.buffer(*buffer)?.clone();
                let slice = match size {
                    Some(size) => buffer.slice(*offset..offset.saturating_add(*size)),
                    None => buffer.slice(*offset..),
                };
                let format = if *format == 0 {
                    wgpu::IndexFormat::Uint16
                } else {
                    wgpu::IndexFormat::Uint32
                };
                match self.render_target(*pass)? {
                    Target::Pass(p) => p.set_index_buffer(slice, format),
                    Target::Bundle(b) => b.set_index_buffer(slice, format),
                }
                Ok(())
            }
            C::Draw {
                pass,
                vertex_count,
                instance_count,
                first_vertex,
                first_instance,
            } => {
                let vertices = *first_vertex..first_vertex.saturating_add(*vertex_count);
                let instances = *first_instance..first_instance.saturating_add(*instance_count);
                match self.render_target(*pass)? {
                    Target::Pass(p) => p.draw(vertices, instances),
                    Target::Bundle(b) => b.draw(vertices, instances),
                }
                Ok(())
            }
            C::DrawIndexed {
                pass,
                index_count,
                instance_count,
                first_index,
                base_vertex,
                first_instance,
            } => {
                let indices = *first_index..first_index.saturating_add(*index_count);
                let instances = *first_instance..first_instance.saturating_add(*instance_count);
                match self.render_target(*pass)? {
                    Target::Pass(p) => p.draw_indexed(indices, *base_vertex, instances),
                    Target::Bundle(b) => b.draw_indexed(indices, *base_vertex, instances),
                }
                Ok(())
            }
            C::DrawIndirect {
                pass,
                buffer,
                offset,
            } => {
                let buffer = self.buffer(*buffer)?.clone();
                match self.render_target(*pass)? {
                    Target::Pass(p) => p.draw_indirect(&buffer, *offset),
                    Target::Bundle(b) => b.draw_indirect(&buffer, *offset),
                }
                Ok(())
            }
            C::DrawIndexedIndirect {
                pass,
                buffer,
                offset,
            } => {
                let buffer = self.buffer(*buffer)?.clone();
                match self.render_target(*pass)? {
                    Target::Pass(p) => p.draw_indexed_indirect(&buffer, *offset),
                    Target::Bundle(b) => b.draw_indexed_indirect(&buffer, *offset),
                }
                Ok(())
            }
            C::SetViewport {
                pass,
                x,
                y,
                width,
                height,
                min_depth,
                max_depth,
            } => {
                self.render_pass(*pass)?
                    .set_viewport(*x, *y, *width, *height, *min_depth, *max_depth);
                Ok(())
            }
            C::SetScissorRect {
                pass,
                x,
                y,
                width,
                height,
            } => {
                self.render_pass(*pass)?
                    .set_scissor_rect(*x, *y, *width, *height);
                Ok(())
            }
            C::SetBlendConstant { pass, color: c } => {
                self.render_pass(*pass)?.set_blend_constant(color(c));
                Ok(())
            }
            C::SetStencilReference { pass, reference } => {
                self.render_pass(*pass)?.set_stencil_reference(*reference);
                Ok(())
            }
            C::BeginOcclusionQuery { pass, index } => {
                self.render_pass(*pass)?.begin_occlusion_query(*index);
                Ok(())
            }
            C::EndOcclusionQuery { pass } => {
                self.render_pass(*pass)?.end_occlusion_query();
                Ok(())
            }
            C::ExecuteBundles { pass, bundles } => {
                let bundles = bundles
                    .iter()
                    .map(|id| match self.obj(*id, "the render bundle")? {
                        Obj::Bundle(bundle) => Ok(bundle.clone()),
                        _ => Err(GpuError::validation("not a render bundle")),
                    })
                    .collect::<Res<Vec<_>>>()?;
                self.render_pass(*pass)?.execute_bundles(bundles.iter());
                Ok(())
            }
            C::SetComputePipeline { pass, pipeline } => {
                let pipeline = match self.obj(*pipeline, "the pipeline")? {
                    Obj::ComputePipeline(p) => p.clone(),
                    _ => return Err(GpuError::validation("not a compute pipeline")),
                };
                self.compute_pass(*pass)?.set_pipeline(&pipeline);
                Ok(())
            }
            C::DispatchWorkgroups { pass, x, y, z } => {
                self.compute_pass(*pass)?.dispatch_workgroups(*x, *y, *z);
                Ok(())
            }
            C::DispatchWorkgroupsIndirect {
                pass,
                buffer,
                offset,
            } => {
                let buffer = self.buffer(*buffer)?.clone();
                self.compute_pass(*pass)?
                    .dispatch_workgroups_indirect(&buffer, *offset);
                Ok(())
            }
            C::End { pass } => {
                match self.objects.remove(pass) {
                    // Dropping a pass ends it and unlocks its encoder.
                    Some(Obj::RenderPass(p)) => drop(p),
                    Some(Obj::ComputePass(p)) => drop(p),
                    Some(other) => {
                        self.objects.insert(*pass, other);
                        return Err(GpuError::validation("end on an invalid pass"));
                    }
                    None => return Err(GpuError::validation("end on an ended pass")),
                }
                self.clear_discarded(*pass);
                Ok(())
            }
            C::FinishBundle {
                bundle,
                encoder,
                descriptor,
            } => {
                let made = match self.objects.remove(encoder) {
                    Some(Obj::BundleEncoder(b)) => {
                        Ok(Obj::Bundle(b.finish(&wgpu::RenderBundleDescriptor {
                            label: label(descriptor.get("label")),
                        })))
                    }
                    _ => Err(GpuError::validation("finish on an invalid bundle encoder")),
                };
                self.insert(*bundle, made)
            }
            C::Submit { buffers } => {
                let mut taken = Vec::with_capacity(buffers.len());
                let mut invalid = None;
                let mut discarding = false;
                for id in buffers.iter() {
                    match self.objects.remove(id) {
                        Some(Obj::CommandBuffer(buffer, discards)) => {
                            taken.push(buffer);
                            discarding |= discards;
                        }
                        other => {
                            if let Some(other) = other {
                                self.objects.insert(*id, other);
                            }
                            invalid = Some(*id);
                        }
                    }
                }
                // One invalid buffer fails the whole submit, as the spec says; the writes stand.
                if invalid.is_some() {
                    self.submit_writes();
                    return Err(GpuError::validation(
                        "submit of a command buffer that is invalid or already submitted",
                    ));
                }
                // The writes since the last submit land before this one's command buffers.
                if self.writes.copies.len() > self.writes.upload_base {
                    let range = self.writes.upload_base..self.writes.copies.len();
                    self.writes.batch.push(BatchStep::Upload(range));
                    self.writes.upload_base = self.writes.copies.len();
                }
                for cb in taken {
                    self.writes.batch.push(BatchStep::Cmd(cb));
                }
                self.writes.discards |= discarding;
                Ok(())
            }
            C::WriteBuffer {
                buffer,
                offset,
                data,
            } => {
                self.declared_copy_dst(*buffer, "writeBuffer")?;
                let Obj::Buffer {
                    buffer: target,
                    size: whole,
                    mapped,
                    pending,
                    destroyed,
                } = self.obj(*buffer, "the buffer")?
                else {
                    return Err(GpuError::validation("not a buffer"));
                };
                let size = data.len() as u64;
                use std::sync::atomic::Ordering::Relaxed;
                // Only a write wgpu would take is staged: one it refuses reports as it did.
                let staged = (1..=STAGED_WRITE).contains(&size)
                    && size.is_multiple_of(4)
                    && offset.is_multiple_of(4)
                    && offset.checked_add(size).is_some_and(|end| end <= *whole)
                    && target.usage().contains(wgpu::BufferUsages::COPY_DST)
                    && mapped.lock().unwrap_or_else(|p| p.into_inner()).is_none()
                    && !pending.load(Relaxed)
                    && !destroyed.load(Relaxed);
                let target = target.clone();
                if staged {
                    let at = self.writes.bytes.len() as u64;
                    self.writes.bytes.extend_from_slice(data);
                    if self.writes.copies.len() > self.writes.upload_base
                        && let Some(last) = self.writes.copies.last_mut()
                        && last.0 == target
                        && last.1 + last.3 == *offset
                        && last.2 + last.3 == at
                    {
                        last.3 += size;
                    } else {
                        self.writes.copies.push((target, *offset, at, size));
                    }
                } else {
                    // Behind the staged writes, which wgpu would otherwise run after it.
                    self.submit_writes();
                    self.queue.write_buffer(&target, *offset, data);
                }
                Ok(())
            }
            C::WriteTexture {
                destination,
                data,
                layout,
                size,
            } => {
                self.submit_writes();
                let texture = self.texture(destination.get("texture").id())?.clone();
                let copy = texture_copy(destination, &texture);
                self.queue
                    .write_texture(copy, data, buffer_layout(layout), extent(size));
                Ok(())
            }
            C::CopyExternalImageToTexture {
                bitmap,
                source_x,
                source_y,
                flip_y,
                destination,
                size,
            } => {
                self.submit_writes();
                use crate::webgpu::external_image;
                let texture = self.texture(destination.get("texture").id())?.clone();
                let copy = texture_copy(destination, &texture);
                let size = extent(size);
                let fail = |why: String| {
                    Err(GpuError::validation(format!(
                        "copyExternalImageToTexture: {why}"
                    )))
                };
                let usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_DST;
                if !texture.usage().contains(usage) {
                    return fail("the texture's usage needs RENDER_ATTACHMENT and COPY_DST".into());
                }
                if texture.dimension() != wgpu::TextureDimension::D2 || texture.sample_count() != 1
                {
                    return fail("the texture must be 2d with one sample".into());
                }
                if !external_image::supported(texture.format()) {
                    return fail(format!("{:?} is not a format it writes", texture.format()));
                }
                let source = match *bitmap {
                    0 => None,
                    id => match self.bitmaps.as_ref().and_then(|bitmaps| {
                        bitmaps.lock().unwrap_or_else(|p| p.into_inner()).get(id)
                    }) {
                        Some(source) => Some(source),
                        None => return fail("the ImageBitmap is closed".into()),
                    },
                };
                if let Some(source) = &source
                    && (u64::from(*source_x) + u64::from(size.width) > u64::from(source.width)
                        || u64::from(*source_y) + u64::from(size.height) > u64::from(source.height))
                {
                    return fail("the copy reaches past the source".into());
                }
                if size.width == 0 || size.height == 0 || size.depth_or_array_layers == 0 {
                    return Ok(());
                }
                let format = texture.format();
                let data = external_image::texels(
                    source.as_deref(),
                    [*source_x, *source_y],
                    [size.width, size.height],
                    *flip_y,
                    destination.get("premultipliedAlpha").bool(),
                    format,
                );
                let row = size.width * format.block_copy_size(None).unwrap_or(4);
                self.queue.write_texture(
                    copy,
                    &data,
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(row),
                        rows_per_image: Some(size.height),
                    },
                    wgpu::Extent3d {
                        depth_or_array_layers: 1,
                        ..size
                    },
                );
                Ok(())
            }
            C::OnSubmittedWorkDone { request } => {
                self.submit_writes();
                let done = Arc::clone(&self.done);
                let waiting = Arc::clone(&self.waiting);
                let request = *request;
                waiting.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                self.queue.on_submitted_work_done(move || {
                    done.lock()
                        .unwrap_or_else(|p| p.into_inner())
                        .push(Done::Work(request));
                    waiting.fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
                });
                Ok(())
            }
            C::PushErrorScope { filter } => {
                self.submit_writes();
                self.scopes.push(Scope {
                    guard: Some(self.device.push_error_scope(wgpu_filter(*filter))),
                    filter: *filter,
                    first: None,
                });
                Ok(())
            }
            C::PopErrorScope { request } => {
                self.submit_writes();
                let result = match self.scopes.pop() {
                    Some(mut scope) => {
                        let later = scope
                            .guard
                            .take()
                            .and_then(|guard| pollster::block_on(guard.pop()))
                            .map(GpuError::from_wgpu);
                        Ok(scope.first.or(later))
                    }
                    None => Err(()),
                };
                self.settle(Done::Scope(*request, result));
                Ok(())
            }
            C::GetCompilationInfo { module, request } => {
                let info = match self.obj(*module, "the shader module") {
                    Ok(Obj::Shader(module)) => {
                        let info = pollster::block_on(module.get_compilation_info());
                        compilation_json(&info)
                    }
                    _ => serde_json::json!([]),
                };
                self.settle(Done::Info(*request, info));
                Ok(())
            }
        }
    }

    /// A write into buffer `id` as the page declared it: a COPY_DST only we added does not count.
    fn declared_copy_dst(&self, id: u32, what: &str) -> Res<()> {
        if self.undeclared_copy_dst.contains(&id) {
            return Err(GpuError::validation(format!(
                "{what}: the destination buffer's usage lacks COPY_DST"
            )));
        }
        Ok(())
    }

    fn encoder(&mut self, id: u32) -> Res<&mut wgpu::CommandEncoder> {
        match self.objects.get_mut(&id) {
            Some(Obj::Encoder(e, _)) => Ok(e),
            _ => Err(GpuError::validation(
                "an invalid, locked or finished command encoder",
            )),
        }
    }

    fn render_pass(&mut self, id: u32) -> Res<&mut wgpu::RenderPass<'static>> {
        match self.objects.get_mut(&id) {
            Some(Obj::RenderPass(p)) => Ok(p),
            _ => Err(GpuError::validation("an ended or invalid render pass")),
        }
    }

    fn compute_pass(&mut self, id: u32) -> Res<&mut wgpu::ComputePass<'static>> {
        match self.objects.get_mut(&id) {
            Some(Obj::ComputePass(p)) => Ok(p),
            _ => Err(GpuError::validation("an ended or invalid compute pass")),
        }
    }

    fn render_target(&mut self, id: u32) -> Res<Target<'_>> {
        match self.objects.get_mut(&id) {
            Some(Obj::RenderPass(p)) => Ok(Target::Pass(p)),
            Some(Obj::BundleEncoder(b)) => Ok(Target::Bundle(b)),
            _ => Err(GpuError::validation(
                "an ended or invalid render pass or bundle encoder",
            )),
        }
    }

    /// Creates a pipeline. Sync (`request` 0): built here, errors go to the page's scopes. Async:
    /// built on the device's compile thread in scopes of its own, so a slow driver compile never
    /// holds the page task; the pipeline lands before its promise settles.
    fn pipeline(&mut self, id: u32, request: u32, plan: Res<Plan>) -> Res<()> {
        if request == 0 {
            let cache = self.pipelines.as_deref().map(|p| p.cache());
            let started = std::time::Instant::now();
            let made = plan.map(|plan| plan.build(&self.device, cache).into());
            trace_pipeline("built", started, cache.is_some());
            if let Some(pipelines) = &self.pipelines {
                pipelines.built();
            }
            return self.insert(id, made);
        }
        let plan = match plan {
            Ok(plan) => plan,
            Err(error) => {
                self.settle(Done::Pipeline(request, Some(("validation", error.message))));
                return self.insert(id, Ok(Obj::Invalid("its descriptor was invalid")));
            }
        };
        // Never handed out before it lands, so nothing names it meanwhile.
        self.objects
            .insert(id, Obj::Invalid("its pipeline is still compiling"));
        let device = self.device.clone();
        let pipelines = self.pipelines.clone();
        let (landed, done, waiting) = (
            Arc::clone(&self.landed),
            Arc::clone(&self.done),
            Arc::clone(&self.waiting),
        );
        waiting.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.compile(Box::new(move || {
            let started = std::time::Instant::now();
            let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
            let internal = device.push_error_scope(wgpu::ErrorFilter::Internal);
            let made = plan.build(&device, pipelines.as_deref().map(|p| p.cache()));
            trace_pipeline("built off the page thread", started, pipelines.is_some());
            if let Some(pipelines) = &pipelines {
                pipelines.built();
            }
            let internal = pollster::block_on(internal.pop());
            let validation = pollster::block_on(validation.pop());
            let error = match (internal, validation) {
                (Some(error), _) => Some(("internal", GpuError::from_wgpu(error).message)),
                (_, Some(error)) => Some(("validation", GpuError::from_wgpu(error).message)),
                _ => None,
            };
            // A pipeline that did not compile is never handed out: its id stays invalid, quietly.
            let made = error.is_none().then_some(made);
            landed
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .push((id, made));
            done.lock()
                .unwrap_or_else(|p| p.into_inner())
                .push(Done::Pipeline(request, error));
            waiting.fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
        }));
        Ok(())
    }

    /// Runs `job` on this device's compile pool, started on first use.
    fn compile(&mut self, job: Job) {
        self.compiler
            .get_or_insert_with(|| CompilePool::new(CompilePool::size()))
            .run(job);
    }

    fn stage(&self, value: &Value<'_>) -> Res<StagePlan> {
        Ok(StagePlan {
            module: self.shader(value.get("module").id())?.clone(),
            entry: value.get("entryPoint").opt().map(|e| e.str().to_owned()),
            constants: constants(value.get("constants"))
                .into_iter()
                .map(|(key, value)| (key.to_owned(), value))
                .collect(),
        })
    }

    fn compute_pipeline(&self, d: &Value<'_>) -> Res<Plan> {
        Ok(Plan::Compute {
            label: label(d.get("label")).map(str::to_owned),
            layout: self.pipeline_layout(d.get("layout").id())?.cloned(),
            stage: self.stage(d.get("compute"))?,
        })
    }

    fn render_pipeline(&self, d: &Value<'_>) -> Res<Plan> {
        let vertex = d.get("vertex");
        let buffers = vertex
            .get("buffers")
            .list()
            .iter()
            .map(|layout| {
                layout
                    .opt()
                    .map(|layout| -> Res<_> {
                        let attributes = layout
                            .get("attributes")
                            .list()
                            .iter()
                            .map(|a| -> Res<_> {
                                Ok(wgpu::VertexAttribute {
                                    format: vertex_format(a.get("format").name())?,
                                    offset: a.get("offset").u64(),
                                    shader_location: a.get("shaderLocation").u32(),
                                })
                            })
                            .collect::<Res<Vec<_>>>()?;
                        let step = if layout.get("stepMode").name() == "instance" {
                            wgpu::VertexStepMode::Instance
                        } else {
                            wgpu::VertexStepMode::Vertex
                        };
                        Ok((layout.get("arrayStride").u64(), step, attributes))
                    })
                    .transpose()
            })
            .collect::<Res<_>>()?;
        let fragment = d
            .get("fragment")
            .opt()
            .map(|f| -> Res<_> {
                let targets = f
                    .get("targets")
                    .list()
                    .iter()
                    .map(|t| t.opt().map(color_target).transpose())
                    .collect::<Res<Vec<_>>>()?;
                Ok((self.stage(f)?, targets))
            })
            .transpose()?;
        let multisample = d.get("multisample");
        Ok(Plan::Render(Box::new(RenderPlan {
            label: label(d.get("label")).map(str::to_owned),
            layout: self.pipeline_layout(d.get("layout").id())?.cloned(),
            vertex: self.stage(vertex)?,
            buffers,
            primitive: primitive_state(d.get("primitive")),
            depth_stencil: d.get("depthStencil").opt().map(depth_stencil).transpose()?,
            multisample: wgpu::MultisampleState {
                count: multisample.get("count").u32(),
                mask: multisample.get("mask").u32() as u64,
                alpha_to_coverage_enabled: multisample.get("alphaToCoverageEnabled").bool(),
            },
            fragment,
        })))
    }

    fn begin_render_pass(&mut self, pass: u32, encoder: u32, d: &Value<'_>) -> Res<Obj> {
        let mut colors = Vec::new();
        let mut discarded = Vec::new();
        for attachment in d.get("colorAttachments").list() {
            colors.push(match attachment.opt() {
                Some(a) => {
                    let view = self.view(a.get("view").id())?.into_owned();
                    let resolve = a
                        .get("resolveTarget")
                        .opt()
                        .map(|id| self.view(id.id()).map(std::borrow::Cow::into_owned))
                        .transpose()?;
                    let load = match a.get("loadOp").name() {
                        "clear" => wgpu::LoadOp::Clear(
                            a.get("clearValue")
                                .opt()
                                .map(color)
                                .unwrap_or(wgpu::Color::TRANSPARENT),
                        ),
                        _ => wgpu::LoadOp::Load,
                    };
                    let slice = a.get("depthSlice").opt().map(Value::u32);
                    let mut store = store_op(a.get("storeOp").name());
                    if store == wgpu::StoreOp::Discard && self.foreign.contains(&a.get("view").id())
                    {
                        store = wgpu::StoreOp::Store;
                        discarded.push((view.clone(), slice));
                    }
                    Some((view, resolve, slice, load, store))
                }
                None => None,
            });
        }
        let depth = d
            .get("depthStencilAttachment")
            .opt()
            .map(|a| -> Res<_> { Ok((self.view(a.get("view").id())?.into_owned(), a)) })
            .transpose()?;
        let writes = self.timestamp_writes(d)?;
        let occlusion = d
            .get("occlusionQuerySet")
            .opt()
            .map(|id| self.query_set(id.id()).cloned())
            .transpose()?;
        let attachments: Vec<Option<wgpu::RenderPassColorAttachment<'_>>> = colors
            .iter()
            .map(|color| {
                color.as_ref().map(|(view, resolve, slice, load, store)| {
                    wgpu::RenderPassColorAttachment {
                        view,
                        depth_slice: *slice,
                        resolve_target: resolve.as_ref(),
                        ops: wgpu::Operations {
                            load: *load,
                            store: *store,
                        },
                    }
                })
            })
            .collect();
        let depth_stencil_attachment = depth.as_ref().map(|(view, a)| {
            let depth_ops = a.get("depthLoadOp").opt().map(|load| wgpu::Operations {
                load: match load.name() {
                    "clear" => {
                        wgpu::LoadOp::Clear(a.get("depthClearValue").opt().map_or(0.0, Value::f32))
                    }
                    _ => wgpu::LoadOp::Load,
                },
                store: a
                    .get("depthStoreOp")
                    .opt()
                    .map_or(wgpu::StoreOp::Store, |s| store_op(s.name())),
            });
            let stencil_ops = a.get("stencilLoadOp").opt().map(|load| wgpu::Operations {
                load: match load.name() {
                    "clear" => wgpu::LoadOp::Clear(a.get("stencilClearValue").u32()),
                    _ => wgpu::LoadOp::Load,
                },
                store: a
                    .get("stencilStoreOp")
                    .opt()
                    .map_or(wgpu::StoreOp::Store, |s| store_op(s.name())),
            });
            wgpu::RenderPassDepthStencilAttachment {
                view,
                depth_ops,
                stencil_ops,
            }
        });
        let depth_stores = depth_stencil_attachment.as_ref().map(|a| {
            let depth = a.depth_ops.as_ref().map(|ops| ops.store);
            [depth, a.stencil_ops.as_ref().map(|ops| ops.store)]
        });
        let mut stores = colors
            .iter()
            .flatten()
            .map(|color| color.4)
            .chain(depth_stores.into_iter().flatten().flatten());
        let discarding = stores.any(|store| store == wgpu::StoreOp::Discard);
        let label = label(d.get("label"));
        let Some(Obj::Encoder(e, discards)) = self.objects.get_mut(&encoder) else {
            return Err(GpuError::validation(
                "beginRenderPass on an invalid encoder",
            ));
        };
        *discards |= discarding;
        if !discarded.is_empty() {
            self.discarded.insert(pass, (encoder, discarded));
        }
        Ok(Obj::RenderPass(Box::new(
            e.begin_render_pass(&wgpu::RenderPassDescriptor {
                label,
                color_attachments: &attachments,
                depth_stencil_attachment,
                timestamp_writes: writes.as_ref().map(|(query_set, beginning, end)| {
                    wgpu::RenderPassTimestampWrites {
                        query_set,
                        beginning_of_pass_write_index: *beginning,
                        end_of_pass_write_index: *end,
                    }
                }),
                occlusion_query_set: occlusion.as_ref(),
                multiview_mask: None,
            })
            .forget_lifetime(),
        )))
    }

    /// Clears to zero what `pass`, just ended, discards.
    fn clear_discarded(&mut self, pass: u32) {
        let Some((encoder, targets)) = self.discarded.remove(&pass) else {
            return;
        };
        let Some(Obj::Encoder(encoder, _)) = self.objects.get_mut(&encoder) else {
            return;
        };
        for (view, depth_slice) in &targets {
            encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: *depth_slice,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
        }
    }

    /// The page's live objects, for stats and tests.
    pub fn live_objects(&self) -> usize {
        self.objects.len()
    }

    /// Bytes the live buffers and textures hold, as their descriptors size them.
    pub fn allocated_bytes(&self) -> u64 {
        self.objects
            .values()
            .map(|object| match object {
                Obj::Buffer { size, .. } => *size,
                Obj::Texture(texture) => texture_bytes(texture),
                _ => 0,
            })
            .sum()
    }

    /// Registers a texture made outside the stream (a canvas slot) under `id`.
    /// `foreign` when wgpu did not make it.
    pub fn adopt_texture(&mut self, id: u32, texture: wgpu::Texture, foreign: bool) -> bool {
        if !self.adopt_texture_id(id) {
            return false;
        }
        if foreign {
            self.foreign.insert(id);
        }
        self.frames.uses.insert(id, [id].into());
        self.objects.insert(id, Obj::Texture(texture));
        true
    }

    /// Takes `id` as an invalid texture: a canvas texture whose slot could not be had. Any use of
    /// it is a validation error, as for a texture created invalid.
    pub fn adopt_invalid(&mut self, id: u32, why: &'static str) -> bool {
        if !self.adopt_texture_id(id) {
            return false;
        }
        self.objects.insert(id, Obj::Invalid(why));
        true
    }

    fn adopt_texture_id(&mut self, id: u32) -> bool {
        self.ids.create(
            id,
            super::generated::KINDS
                .iter()
                .position(|k| *k == "texture")
                .unwrap_or(1) as u8,
        )
    }

    /// A canvas configuration as the slots are made: `{ format, usage, viewFormats, alphaMode }`
    /// from `configure`, the types already checked by the page. Answers the description and
    /// whether the canvas is opaque.
    pub fn canvas_config(&self, json: &str) -> Res<(super::ring::SlotDesc, bool)> {
        let config: serde_json::Value = serde_json::from_str(json)
            .map_err(|error| GpuError::validation(format!("configure: {error}")))?;
        let name = config["format"].as_str().unwrap_or_default();
        let format = texture_format(name)?;
        let bits = config["usage"].as_u64().unwrap_or(0x10) as u32;
        // Spec: a canvas texture may be stored to only where its format allows; slots never are.
        if bits & 0x08 != 0 {
            return Err(GpuError::validation(
                "configure: a canvas texture cannot be STORAGE_BINDING here; draw into a texture of your own and copy",
            ));
        }
        let usage = texture_usage(bits)?;
        let mut view_formats = Vec::new();
        for view in config["viewFormats"].as_array().into_iter().flatten() {
            let view_name = view.as_str().unwrap_or_default();
            let view_format = texture_format(view_name)?;
            // Views of a canvas texture are its format or its sRGB twin.
            if view_format != format
                && view_format.remove_srgb_suffix() != format.remove_srgb_suffix()
            {
                return Err(GpuError::validation(format!(
                    "configure: viewFormats has {view_name}, which is not {name} or its -srgb twin"
                )));
            }
            if view_format != format && !view_formats.contains(&view_format) {
                view_formats.push(view_format);
            }
        }
        let opaque = config["alphaMode"].as_str() != Some("premultiplied");
        Ok((
            super::ring::SlotDesc {
                size: [0, 0],
                format,
                usage,
                view_formats,
            },
            opaque,
        ))
    }

    /// Expire the frame without recycling ids still held by the page.
    pub fn invalidate(&mut self, id: u32, why: &'static str) {
        if let Some(handles) = self.frames.uses.remove(&id) {
            for handle in handles {
                if let Some(object) = self.objects.get_mut(&handle) {
                    *object = Obj::Invalid(why);
                }
            }
        } else if let Some(object) = self.objects.get_mut(&id) {
            *object = Obj::Invalid(why);
        }
    }
}

impl Drop for Exec {
    fn drop(&mut self) {
        // Scopes pop innermost first, as wgpu requires.
        while let Some(scope) = self.scopes.pop() {
            drop(scope);
        }
    }
}

/// A programmable stage with its module held.
struct StagePlan {
    module: wgpu::ShaderModule,
    entry: Option<String>,
    constants: Vec<(String, f64)>,
}

impl StagePlan {
    fn constants(&self) -> Vec<(&str, f64)> {
        self.constants
            .iter()
            .map(|(k, v)| (k.as_str(), *v))
            .collect()
    }

    fn options<'a>(constants: &'a [(&'a str, f64)]) -> wgpu::PipelineCompilationOptions<'a> {
        wgpu::PipelineCompilationOptions {
            constants,
            zero_initialize_workgroup_memory: true,
        }
    }
}

struct RenderPlan {
    label: Option<String>,
    layout: Option<wgpu::PipelineLayout>,
    vertex: StagePlan,
    buffers: Vec<Option<(u64, wgpu::VertexStepMode, Vec<wgpu::VertexAttribute>)>>,
    primitive: wgpu::PrimitiveState,
    depth_stencil: Option<wgpu::DepthStencilState>,
    multisample: wgpu::MultisampleState,
    fragment: Option<(StagePlan, Vec<Option<wgpu::ColorTargetState>>)>,
}

/// Dev builds: each pipeline's build time, and whether a pipeline cache was in play.
fn trace_pipeline(how: &str, started: std::time::Instant, cached: bool) {
    super::ring::trace(format_args!(
        "pipeline {how} in {:.1} ms, {}",
        started.elapsed().as_secs_f64() * 1e3,
        if cached { "with the cache" } else { "no cache" }
    ));
}

type Job = Box<dyn FnOnce() + Send>;

/// A device's compile threads: pipelines compile side by side, as Metal and Vulkan allow on one
/// device, so a page's burst of async pipelines takes its longest few, not their sum.
struct CompilePool {
    jobs: Option<std::sync::mpsc::Sender<Job>>,
}

impl CompilePool {
    /// One core is left to the page and render threads.
    fn size() -> usize {
        std::thread::available_parallelism()
            .map_or(1, |n| n.get().saturating_sub(1))
            .clamp(1, 4)
    }

    fn new(threads: usize) -> Self {
        let (sender, receiver) = std::sync::mpsc::channel::<Job>();
        let receiver = Arc::new(Mutex::new(receiver));
        let started = (0..threads)
            .filter(|_| {
                let receiver = Arc::clone(&receiver);
                std::thread::Builder::new()
                    .name("webgpu-pipelines".into())
                    .spawn(move || {
                        loop {
                            // The lock is held only to take a job, never while it runs.
                            let job = receiver.lock().unwrap_or_else(|p| p.into_inner()).recv();
                            match job {
                                Ok(job) => job(),
                                Err(_) => return,
                            }
                        }
                    })
                    .is_ok()
            })
            .count();
        Self {
            jobs: (started > 0).then_some(sender),
        }
    }

    /// Runs `job` on a pool thread, or here when no thread could start.
    fn run(&self, job: Job) {
        match &self.jobs {
            Some(jobs) => {
                if let Err(job) = jobs.send(job) {
                    (job.0)()
                }
            }
            None => job(),
        }
    }
}

/// A built pipeline: what the compile thread hands back.
enum Built {
    Render(wgpu::RenderPipeline),
    Compute(wgpu::ComputePipeline),
}

impl From<Built> for Obj {
    fn from(built: Built) -> Self {
        match built {
            Built::Render(pipeline) => Obj::RenderPipeline(pipeline),
            Built::Compute(pipeline) => Obj::ComputePipeline(pipeline),
        }
    }
}

/// A pipeline descriptor that owns what it names, so it can be built on another thread.
enum Plan {
    Render(Box<RenderPlan>),
    Compute {
        label: Option<String>,
        layout: Option<wgpu::PipelineLayout>,
        stage: StagePlan,
    },
}

impl Plan {
    fn build(&self, device: &wgpu::Device, cache: Option<&wgpu::PipelineCache>) -> Built {
        match self {
            Plan::Compute {
                label,
                layout,
                stage,
            } => {
                let constants = stage.constants();
                Built::Compute(
                    device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                        label: label.as_deref(),
                        layout: layout.as_ref(),
                        module: &stage.module,
                        entry_point: stage.entry.as_deref(),
                        compilation_options: StagePlan::options(&constants),
                        cache,
                    }),
                )
            }
            Plan::Render(plan) => {
                let buffers: Vec<Option<wgpu::VertexBufferLayout<'_>>> = plan
                    .buffers
                    .iter()
                    .map(|buffer| {
                        buffer
                            .as_ref()
                            .map(|(stride, step, attributes)| wgpu::VertexBufferLayout {
                                array_stride: *stride,
                                step_mode: *step,
                                attributes,
                            })
                    })
                    .collect();
                let vertex_constants = plan.vertex.constants();
                let fragment_constants = plan.fragment.as_ref().map(|(f, _)| f.constants());
                let fragment = plan.fragment.as_ref().zip(fragment_constants.as_ref()).map(
                    |((stage, targets), constants)| wgpu::FragmentState {
                        module: &stage.module,
                        entry_point: stage.entry.as_deref(),
                        compilation_options: StagePlan::options(constants),
                        targets,
                    },
                );
                Built::Render(
                    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                        label: plan.label.as_deref(),
                        layout: plan.layout.as_ref(),
                        vertex: wgpu::VertexState {
                            module: &plan.vertex.module,
                            entry_point: plan.vertex.entry.as_deref(),
                            compilation_options: StagePlan::options(&vertex_constants),
                            buffers: &buffers,
                        },
                        primitive: plan.primitive,
                        depth_stencil: plan.depth_stencil.clone(),
                        multisample: plan.multisample,
                        fragment,
                        multiview_mask: None,
                        cache,
                    }),
                )
            }
        }
    }
}

enum Target<'a> {
    Pass(&'a mut wgpu::RenderPass<'static>),
    Bundle(&'a mut wgpu::RenderBundleEncoder<'static>),
}

fn texture_descriptor(
    descriptor: &Value<'_>,
    create: impl FnOnce(&[wgpu::TextureFormat]) -> Res<Obj>,
) -> Res<Obj> {
    let formats = descriptor
        .get("viewFormats")
        .list()
        .iter()
        .map(|f| texture_format(f.name()))
        .collect::<Res<Vec<_>>>()?;
    create(&formats)
}

/// A texture's bytes over its mips and samples, from its format's block size.
fn texture_bytes(texture: &wgpu::Texture) -> u64 {
    let format = texture.format();
    let (bw, bh) = format.block_dimensions();
    let block = format
        .block_copy_size(None)
        .or_else(|| format.target_pixel_byte_cost())
        .unwrap_or(4);
    let size = texture.size();
    let layers = u64::from(size.depth_or_array_layers);
    (0..texture.mip_level_count())
        .map(|mip| {
            let width = (size.width >> mip).max(1).div_ceil(bw);
            let height = (size.height >> mip).max(1).div_ceil(bh);
            let depth = if texture.dimension() == wgpu::TextureDimension::D3 {
                (layers >> mip).max(1)
            } else {
                layers
            };
            u64::from(width) * u64::from(height) * depth * u64::from(block)
        })
        .sum::<u64>()
        * u64::from(texture.sample_count())
}

#[cfg(test)]
mod compile_pool_tests {
    use super::CompilePool;
    use std::sync::{Arc, Barrier, mpsc};
    use std::time::Duration;

    #[test]
    fn pool_jobs_run_side_by_side() {
        let pool = CompilePool::new(2);
        let barrier = Arc::new(Barrier::new(2));
        let (done, finished) = mpsc::channel();
        for _ in 0..2 {
            let (barrier, done) = (Arc::clone(&barrier), done.clone());
            pool.run(Box::new(move || {
                barrier.wait();
                done.send(()).unwrap();
            }));
        }
        for _ in 0..2 {
            finished
                .recv_timeout(Duration::from_secs(10))
                .expect("both jobs met at the barrier, so they ran at once");
        }
    }
}
