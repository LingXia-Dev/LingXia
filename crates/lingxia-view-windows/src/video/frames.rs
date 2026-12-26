//! A player's frames as textures of the renderer's device. On Direct3D 12 the player draws into
//! textures both devices share and fences order the two, so no pixel reaches the CPU. The player's
//! own thread draws each frame as it arrives: that call blocks for milliseconds, which the
//! renderer's thread is spared. Elsewhere, and where sharing is refused, each frame is read back
//! and uploaded when it is drawn.
use lingxia_view::renderer::gpu::{create_texture, wgpu};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use windows::Graphics::DirectX::Direct3D11::IDirect3DSurface;
use windows::Media::Playback::MediaPlayer;
use windows::Win32::Foundation::{
    CloseHandle, E_ABORT, GENERIC_ALL, HANDLE, HMODULE, LUID, WAIT_OBJECT_0,
};
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_UNKNOWN};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_CPU_ACCESS_READ,
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_FENCE_FLAG_SHARED, D3D11_MAP_READ,
    D3D11_MAPPED_SUBRESOURCE, D3D11_RESOURCE_MISC_SHARED, D3D11_RESOURCE_MISC_SHARED_NTHANDLE,
    D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, D3D11_USAGE_STAGING,
    D3D11CreateDevice, ID3D11Device, ID3D11Device5, ID3D11DeviceContext, ID3D11DeviceContext4,
    ID3D11Fence, ID3D11Multithread, ID3D11Texture2D,
};
use windows::Win32::Graphics::Direct3D12::{ID3D12Device, ID3D12Fence, ID3D12Resource};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory2, DXGI_CREATE_FACTORY_FLAGS, DXGI_SHARED_RESOURCE_READ,
    DXGI_SHARED_RESOURCE_WRITE, IDXGIAdapter, IDXGIFactory4, IDXGIResource1, IDXGISurface,
};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::Win32::System::WinRT::Direct3D11::CreateDirect3D11SurfaceFromDXGISurface;
use windows::core::{Error, Interface, PCWSTR, Result};

type Dx12 = wgpu::hal::api::Dx12;

/// Textures a player cycles through: one shown, one ready, one being drawn.
const SLOTS: usize = 3;
/// How long a texture may take to leave the renderer's queue before its player's frames are no
/// longer shared, in milliseconds.
const FREE_WITHIN: u32 = 1000;
/// Frames the player may refuse to draw into shared textures before the first one arrives.
const REFUSALS: u32 = 30;

/// A Direct3D 11 device players draw with, one per graphics adapter while any player uses it.
struct D3d11 {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
}

// SAFETY: a Direct3D 11 device is free-threaded, and its context is multithread-protected.
unsafe impl Send for D3d11 {}
unsafe impl Sync for D3d11 {}

type AdapterKey = Option<(i32, u32)>;
static DEVICES: Mutex<Vec<(AdapterKey, Weak<D3d11>)>> = Mutex::new(Vec::new());
/// The adapter the renderer last drew on.
static RENDERER: Mutex<Option<LUID>> = Mutex::new(None);

impl D3d11 {
    /// The device on adapter `luid`, or on the system's default one.
    fn on(luid: Option<LUID>) -> Result<Arc<Self>> {
        let key = luid.map(|luid| (luid.HighPart, luid.LowPart));
        let mut devices = DEVICES.lock().unwrap_or_else(|p| p.into_inner());
        devices.retain(|(_, device)| device.strong_count() > 0);
        let live = devices
            .iter()
            .filter(|(at, _)| *at == key)
            .find_map(|(_, device)| device.upgrade())
            // SAFETY: a query. A removed device (driver update, reset) is left to its players.
            .filter(|d3d| unsafe { d3d.device.GetDeviceRemovedReason() }.is_ok());
        if let Some(live) = live {
            return Ok(live);
        }
        devices.retain(|(at, _)| *at != key);
        let made = Arc::new(Self::create(luid)?);
        devices.push((key, Arc::downgrade(&made)));
        Ok(made)
    }

    fn create(luid: Option<LUID>) -> Result<Self> {
        // SAFETY: plain Direct3D 11 creation; every out-pointer is checked.
        unsafe {
            let adapter: Option<IDXGIAdapter> = match luid {
                Some(luid) => {
                    let factory: IDXGIFactory4 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0))?;
                    Some(factory.EnumAdapterByLuid(luid)?)
                }
                None => None,
            };
            let kind = if adapter.is_some() {
                D3D_DRIVER_TYPE_UNKNOWN
            } else {
                D3D_DRIVER_TYPE_HARDWARE
            };
            let (mut device, mut context) = (None, None);
            D3D11CreateDevice(
                adapter.as_ref(),
                kind,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )?;
            let device: ID3D11Device = device.ok_or_else(Error::empty)?;
            let context: ID3D11DeviceContext = context.ok_or_else(Error::empty)?;
            // The players' frame copies and ours share the immediate context.
            let _ = device
                .cast::<ID3D11Multithread>()?
                .SetMultithreadProtected(true);
            Ok(Self { device, context })
        }
    }

    fn texture(&self, desc: &D3D11_TEXTURE2D_DESC) -> Result<ID3D11Texture2D> {
        let mut texture = None;
        // SAFETY: a description of a plain 2D texture; the out-pointer is checked.
        unsafe {
            self.device
                .CreateTexture2D(desc, None, Some(&mut texture))?
        };
        texture.ok_or_else(Error::empty)
    }
}

/// A texture the player can draw a frame of `size` into.
fn drawable(size: [u32; 2]) -> D3D11_TEXTURE2D_DESC {
    D3D11_TEXTURE2D_DESC {
        Width: size[0],
        Height: size[1],
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
        CPUAccessFlags: 0,
        MiscFlags: 0,
    }
}

/// `texture` as the player takes it.
fn surface(texture: &ID3D11Texture2D) -> Result<IDirect3DSurface> {
    // SAFETY: wraps a texture this module made.
    unsafe { CreateDirect3D11SurfaceFromDXGISurface(&texture.cast::<IDXGISurface>()?)?.cast() }
}

fn frame_descriptor(
    size: [u32; 2],
    usage: wgpu::TextureUsages,
) -> wgpu::TextureDescriptor<'static> {
    wgpu::TextureDescriptor {
        label: Some("LingXia video frame"),
        size: extent(size),
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Bgra8Unorm,
        usage,
        view_formats: &[],
        texture_binding_view_dimension: None,
    }
}

fn extent([width, height]: [u32; 2]) -> wgpu::Extent3d {
    wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    }
}

/// A handle this module closes.
struct Owned(HANDLE);

impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: this handle's owner.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// One GPU timeline both devices see.
struct Timeline {
    d3d11: ID3D11Fence,
    d3d12: ID3D12Fence,
}

impl Timeline {
    fn new(d3d11: &ID3D11Device5, d3d12: &ID3D12Device) -> Result<Self> {
        let (mut ours, mut theirs) = (None::<ID3D11Fence>, None::<ID3D12Fence>);
        // SAFETY: the handle lives until the other device has opened it; out-pointers are checked.
        unsafe {
            d3d11.CreateFence(0, D3D11_FENCE_FLAG_SHARED, &mut ours)?;
            let ours = ours.ok_or_else(Error::empty)?;
            let handle = Owned(ours.CreateSharedHandle(None, GENERIC_ALL.0, PCWSTR::null())?);
            d3d12.OpenSharedHandle(handle.0, &mut theirs)?;
            Ok(Self {
                d3d11: ours,
                d3d12: theirs.ok_or_else(Error::empty)?,
            })
        }
    }
}

struct Slot {
    surface: IDirect3DSurface,
    texture: wgpu::Texture,
}

/// The textures of one size the player draws into and the renderer samples in place.
struct Pool {
    /// Keeps the adapter's device for the player's later sizes.
    _d3d: Arc<D3d11>,
    context: ID3D11DeviceContext4,
    renderer: wgpu::Device,
    size: [u32; 2],
    slots: Vec<Slot>,
    /// Signalled when a frame is drawn; the renderer's queue waits for it.
    drawn: Timeline,
    drawn_value: AtomicU64,
    /// Signalled when the renderer's draws of the frames before are done.
    read: Timeline,
    freed: Owned,
}

// SAFETY: the Direct3D objects are free-threaded, the context is multithread-protected, and one
// thread at a time uses `freed` (`Frames::drawer`).
unsafe impl Send for Pool {}
unsafe impl Sync for Pool {}

impl Pool {
    fn new(renderer: &wgpu::Device, size: [u32; 2]) -> Result<Self> {
        // SAFETY: the renderer's device is only read, to open what this makes.
        let d3d12 = &unsafe { renderer.as_hal::<Dx12>() }
            .ok_or_else(Error::empty)?
            .raw_device()
            .clone();
        // SAFETY: a query.
        let luid = unsafe { d3d12.GetAdapterLuid() };
        *RENDERER.lock().unwrap_or_else(|p| p.into_inner()) = Some(luid);
        let d3d = D3d11::on(Some(luid))?;
        let device: ID3D11Device5 = d3d.device.cast()?;
        let slots = (0..SLOTS)
            .map(|_| Self::slot(&d3d, d3d12, renderer, size))
            .collect::<Result<Vec<_>>>()?;
        Ok(Self {
            context: d3d.context.cast()?,
            renderer: renderer.clone(),
            size,
            slots,
            drawn: Timeline::new(&device, d3d12)?,
            drawn_value: AtomicU64::new(0),
            read: Timeline::new(&device, d3d12)?,
            // SAFETY: an unnamed auto-reset event.
            freed: Owned(unsafe { CreateEventW(None, false, false, PCWSTR::null()) }?),
            _d3d: d3d,
        })
    }

    /// Draws `player`'s newest frame into slot `index` once the renderer is done with it. The
    /// `drawn` value that marks it; `None` while the player has no frame decoded.
    fn draw(&self, player: &MediaPlayer, index: usize, free_at: u64) -> Result<Option<u64>> {
        // The player may draw on a device of its own, which no wait on `context` would hold back:
        // the texture has to be free by now.
        // SAFETY: a fence and an event of this pool.
        unsafe {
            // Asked again after each wake: one left from a wait that ran out may end this one.
            while self.read.d3d12.GetCompletedValue() < free_at {
                self.read
                    .d3d12
                    .SetEventOnCompletion(free_at, self.freed.0)?;
                if WaitForSingleObject(self.freed.0, FREE_WITHIN) != WAIT_OBJECT_0 {
                    return Err(Error::new(E_ABORT, "the renderer keeps its last frame"));
                }
            }
        }
        if let Err(error) = player.CopyFrameToVideoSurface(&self.slots[index].surface) {
            log::debug!(target: "lingxia_view", "video frame copy: {error}");
            return Ok(None);
        }
        let value = self.drawn_value.fetch_add(1, Ordering::Relaxed) + 1;
        // SAFETY: a fence of this context's device.
        unsafe {
            self.context.Signal(&self.drawn.d3d11, value)?;
            // Unflushed, the signal could stay behind the renderer's wait for it.
            self.context.Flush();
        }
        Ok(Some(value))
    }

    fn slot(
        d3d: &D3d11,
        d3d12: &ID3D12Device,
        renderer: &wgpu::Device,
        size: [u32; 2],
    ) -> Result<Slot> {
        let ours = d3d.texture(&D3D11_TEXTURE2D_DESC {
            MiscFlags: (D3D11_RESOURCE_MISC_SHARED.0 | D3D11_RESOURCE_MISC_SHARED_NTHANDLE.0)
                as u32,
            ..drawable(size)
        })?;
        let mut theirs: Option<ID3D12Resource> = None;
        // SAFETY: the handle lives until the renderer's device has opened it.
        unsafe {
            let handle = Owned(ours.cast::<IDXGIResource1>()?.CreateSharedHandle(
                None,
                DXGI_SHARED_RESOURCE_READ.0 | DXGI_SHARED_RESOURCE_WRITE.0,
                PCWSTR::null(),
            )?);
            d3d12.OpenSharedHandle(handle.0, &mut theirs)?;
        }
        let theirs = theirs.ok_or_else(Error::empty)?;
        // Sampled only: it then never leaves the state both devices may read it in, which wgpu
        // does not track across them.
        let descriptor = frame_descriptor(size, wgpu::TextureUsages::TEXTURE_BINDING);
        // SAFETY: a 2D, one-mip, one-layer BGRA texture of `size`, opened on this very device; the
        // player draws the whole of it before it is handed out.
        let texture = unsafe {
            renderer.create_texture_from_hal::<Dx12>(
                wgpu::hal::dx12::Device::texture_from_raw(
                    theirs,
                    descriptor.format,
                    descriptor.dimension,
                    descriptor.size,
                    1,
                    1,
                    None,
                ),
                &descriptor,
                wgpu::TextureUses::RESOURCE,
                true,
            )
        };
        Ok(Slot {
            surface: surface(&ours)?,
            texture,
        })
    }
}

/// Which slot of a pool is where.
struct SharedFrames {
    pool: Arc<Pool>,
    shown: Option<usize>,
    /// Drawn and not yet taken, with its `drawn` value.
    ready: Option<(usize, u64)>,
    /// The `read` value past which the renderer no longer samples each slot.
    free_at: [u64; SLOTS],
    read_value: u64,
}

impl SharedFrames {
    /// A slot neither shown nor ready.
    fn idle(&self) -> usize {
        (0..SLOTS)
            .find(|at| self.shown != Some(*at) && self.ready.is_none_or(|(ready, _)| ready != *at))
            .expect("more slots than places")
    }

    /// Hands the ready frame to the renderer, which gives back the one shown until now.
    fn take(&mut self, queue: &wgpu::Queue) -> Result<Option<wgpu::Texture>> {
        let Some((index, drawn)) = self.ready.take() else {
            return Ok(None);
        };
        // SAFETY: fences of the renderer's device, on its free-threaded queue.
        unsafe {
            let hal = queue.as_hal::<Dx12>().ok_or_else(Error::empty)?;
            // Every draw of the frame shown until now has been submitted: past this point on the
            // renderer's queue it is free.
            if let Some(shown) = self.shown {
                self.read_value += 1;
                hal.as_raw()
                    .Signal(&self.pool.read.d3d12, self.read_value)?;
                self.free_at[shown] = self.read_value;
            }
            hal.add_wait_fence(self.pool.drawn.d3d12.clone(), drawn);
        }
        self.shown = Some(index);
        Ok(Some(self.pool.slots[index].texture.clone()))
    }
}

/// Frames read back and uploaded.
struct CopiedFrames {
    d3d: Arc<D3d11>,
    renderer: wgpu::Device,
    size: [u32; 2],
    drawn: ID3D11Texture2D,
    surface: IDirect3DSurface,
    read: ID3D11Texture2D,
    /// Rewritten each frame: wgpu orders the write after draws that read the last one.
    texture: wgpu::Texture,
}

impl CopiedFrames {
    fn new(renderer: &wgpu::Device, size: [u32; 2]) -> Result<Self> {
        let d3d = D3d11::on(None)?;
        let drawn = d3d.texture(&drawable(size))?;
        let read = d3d.texture(&D3D11_TEXTURE2D_DESC {
            Usage: D3D11_USAGE_STAGING,
            BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            ..drawable(size)
        })?;
        Ok(Self {
            renderer: renderer.clone(),
            size,
            surface: surface(&drawn)?,
            drawn,
            read,
            texture: create_texture(
                renderer,
                &frame_descriptor(
                    size,
                    wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                ),
            ),
            d3d,
        })
    }

    fn take(&mut self, player: &MediaPlayer, queue: &wgpu::Queue) -> Result<Option<wgpu::Texture>> {
        if let Err(error) = player.CopyFrameToVideoSurface(&self.surface) {
            // No frame decoded yet: the next frame event brings one.
            log::debug!(target: "lingxia_view", "video frame copy: {error}");
            return Ok(None);
        }
        let context = &self.d3d.context;
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        // SAFETY: textures of this device; the mapping holds `RowPitch` bytes for each row until
        // it is released, after the read.
        unsafe {
            context.CopyResource(&self.read, &self.drawn);
            context.Map(&self.read, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
            let bytes = std::slice::from_raw_parts(
                mapped.pData.cast::<u8>(),
                mapped.RowPitch as usize * self.size[1] as usize,
            );
            queue.write_texture(
                self.texture.as_image_copy(),
                bytes,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(mapped.RowPitch),
                    rows_per_image: Some(self.size[1]),
                },
                extent(self.size),
            );
            context.Unmap(&self.read, 0);
        }
        Ok(Some(self.texture.clone()))
    }
}

/// How one player's frames reach the renderer.
#[derive(Default)]
pub(super) struct Frames {
    /// Held while the player draws, so one thread at a time picks a slot.
    drawer: Mutex<()>,
    state: Mutex<State>,
    /// The player has a frame newer than any drawn or ready; [`Self::take`] fetches it.
    due: AtomicBool,
}

#[derive(Default)]
struct State {
    shared: Option<SharedFrames>,
    copied: Option<CopiedFrames>,
    /// Sharing was refused: this player's frames are copied from then on.
    copy_only: bool,
    /// The device the first frame will need, made while the player opens.
    warm: Option<Arc<D3d11>>,
    /// Draws are as slow as the CPU: frames are drawn when shown, not as they arrive.
    on_demand: bool,
    refused: u32,
}

// SAFETY: Direct3D objects of a multithread-protected device, reached under the lock.
unsafe impl Send for State {}

impl Frames {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Makes the Direct3D 11 device ready, off the renderer's thread: that takes milliseconds.
    pub(super) fn warm() -> Self {
        let luid = *RENDERER.lock().unwrap_or_else(|p| p.into_inner());
        let frames = Self::default();
        frames.state().warm = luid.and_then(|luid| D3d11::on(Some(luid)).ok());
        frames
    }

    /// Has the next [`Self::take`] fetch the player's newest frame itself.
    pub(super) fn set_due(&self) {
        self.due.store(true, Ordering::Release);
    }

    pub(super) fn has_new(&self) -> bool {
        self.due.load(Ordering::Acquire)
            || self
                .state()
                .shared
                .as_ref()
                .is_some_and(|s| s.ready.is_some())
    }

    /// `player` has a new frame of `size`. On the player's own thread: draws it ahead of the
    /// renderer once there are textures for it.
    pub(super) fn arrived(&self, player: &MediaPlayer, size: [u32; 2]) {
        let ahead = {
            let state = self.state();
            !state.on_demand && state.shared.as_ref().is_some_and(|s| s.pool.size == size)
        };
        if !(ahead && matches!(self.draw(player), Ok(true))) {
            self.set_due();
        }
    }

    /// Draws the newest frame into an idle shared texture, which is then ready.
    fn draw(&self, player: &MediaPlayer) -> Result<bool> {
        let _drawing = self.drawer.lock().unwrap_or_else(|p| p.into_inner());
        let (pool, index, free_at) = {
            let state = self.state();
            let Some(shared) = &state.shared else {
                return Ok(false);
            };
            let index = shared.idle();
            (shared.pool.clone(), index, shared.free_at[index])
        };
        // Unlocked: the renderer takes the ready frame meanwhile.
        let Some(value) = pool.draw(player, index, free_at)? else {
            return Ok(false);
        };
        if let Some(shared) = &mut self.state().shared
            && Arc::ptr_eq(&shared.pool, &pool)
        {
            shared.ready = Some((index, value));
        }
        Ok(true)
    }

    /// The newest frame of `player`, `size` pixels large, when it is new.
    pub(super) fn take(
        &self,
        player: &MediaPlayer,
        size: [u32; 2],
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> Result<Option<wgpu::Texture>> {
        let due = self.due.swap(false, Ordering::AcqRel);
        if !self.state().copy_only {
            match self.take_shared(player, size, device, queue, due) {
                Ok(Some(texture)) => {
                    self.state().refused = 0;
                    return Ok(Some(texture));
                }
                Ok(None) => {
                    let mut state = self.state();
                    let shown = state.shared.as_ref().is_some_and(|s| s.shown.is_some());
                    state.refused += u32::from(due && !shown);
                    if state.refused < REFUSALS {
                        return Ok(None);
                    }
                    state.stop_sharing("the player draws into none of them");
                }
                Err(error) => self.state().stop_sharing(&error.to_string()),
            }
        } else if !due {
            return Ok(None);
        }
        let mut state = self.state();
        let fits = |c: &CopiedFrames| c.size == size && c.renderer == *device;
        if !state.copied.as_ref().is_some_and(fits) {
            state.copied = Some(CopiedFrames::new(device, size)?);
        }
        let copied = state.copied.as_mut().expect("made above");
        copied.take(player, queue)
    }

    fn take_shared(
        &self,
        player: &MediaPlayer,
        size: [u32; 2],
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        due: bool,
    ) -> Result<Option<wgpu::Texture>> {
        let fits = |s: &SharedFrames| s.pool.size == size && s.pool.renderer == *device;
        let made = {
            let mut state = self.state();
            let missing = !state.shared.as_ref().is_some_and(fits);
            if missing {
                state.on_demand = device.adapter_info().device_type == wgpu::DeviceType::Cpu;
                state.shared = Some(SharedFrames {
                    pool: Arc::new(Pool::new(device, size)?),
                    shown: None,
                    ready: None,
                    free_at: [0; SLOTS],
                    read_value: 0,
                });
            }
            missing
        };
        if due || made {
            self.draw(player)?;
        }
        match &mut self.state().shared {
            Some(shared) => shared.take(queue),
            None => Ok(None),
        }
    }
}

impl State {
    fn stop_sharing(&mut self, why: &str) {
        log::info!(target: "lingxia_view", "video frames are copied through memory: {why}");
        self.copy_only = true;
        self.shared = None;
    }
}

#[cfg(test)]
mod tests;
