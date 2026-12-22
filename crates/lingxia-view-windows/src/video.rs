//! The GPU renderer's `<video>` on Windows' own player: `MediaPlayer` in frame-server mode, with an
//! `AdaptiveMediaSource` for HLS and DASH so the OS fetches segments, adapts and honours a pinned
//! rendition. Each new frame is copied into a texture of this player's D3D11 device and uploaded.
use lingxia_view::hls;
use lingxia_view::renderer::gpu::video::{Player, install as install_opener};
use lingxia_view::renderer::gpu::wgpu;
use lingxia_view::scene::video::{Settings, Status, VideoError, VideoOp};
use std::cell::Cell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex, Once};
use windows::Foundation::{IReference, PropertyValue, TimeSpan, TypedEventHandler, Uri};
use windows::Graphics::DirectX::Direct3D11::IDirect3DSurface;
use windows::Media::Core::MediaSource;
use windows::Media::Playback::{
    MediaPlaybackSession, MediaPlaybackState, MediaPlayer, MediaPlayerError,
    MediaPlayerFailedEventArgs,
};
use windows::Media::Streaming::Adaptive::{
    AdaptiveMediaSource, AdaptiveMediaSourceCreationStatus,
    AdaptiveMediaSourceDownloadCompletedEventArgs,
    AdaptiveMediaSourcePlaybackBitrateChangedEventArgs, AdaptiveMediaSourceResourceType,
};
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_CPU_ACCESS_READ,
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE, D3D11_SDK_VERSION,
    D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, D3D11_USAGE_STAGING, D3D11CreateDevice,
    ID3D11Device, ID3D11DeviceContext, ID3D11Multithread, ID3D11Texture2D,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::IDXGISurface;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::WinRT::Direct3D11::CreateDirect3D11SurfaceFromDXGISurface;
use windows::core::{HSTRING, IInspectable, Interface, Ref};

pub(crate) fn install() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| install_opener(open));
}

/// Master playlists' renditions by URL, so a player lists its qualities by label.
static MANIFESTS: LazyLock<Mutex<HashMap<String, Vec<hls::Rendition>>>> =
    LazyLock::new(Default::default);

/// Records the playlist read for `url`; players of it list and pin its renditions from now on.
pub(crate) fn store_manifest(url: &str, playlist: &str) {
    let renditions = hls::renditions(playlist);
    manifests().insert(url.to_owned(), renditions);
}

pub(crate) fn has_manifest(url: &str) -> bool {
    manifests().contains_key(url)
}

fn manifests() -> std::sync::MutexGuard<'static, HashMap<String, Vec<hls::Rendition>>> {
    MANIFESTS.lock().unwrap_or_else(|p| p.into_inner())
}

fn open(url: &str) -> Result<Box<dyn Player>, String> {
    Video::open(url)
        .map(|video| Box::new(video) as Box<dyn Player>)
        .map_err(|error| format!("VIDEO_NO_PLAYER: {error}"))
}

/// The player is agile; each thread that calls it joins the MTA once.
fn join_mta() {
    thread_local! {
        static JOINED: () = {
            // SAFETY: no arguments; a thread already in an apartment keeps it.
            let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        };
    }
    JOINED.with(|_| ());
}

fn is_adaptive(url: &str) -> bool {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    hls::is_playlist(url) || path.ends_with(".mpd")
}

fn seconds(span: TimeSpan) -> f64 {
    span.Duration as f64 / 1e7
}

fn span(seconds: f64) -> TimeSpan {
    TimeSpan {
        Duration: (seconds.max(0.0) * 1e7) as i64,
    }
}

fn reference(value: u32) -> windows::core::Result<IReference<u32>> {
    PropertyValue::CreateUInt32(value)?.cast()
}

/// What the player reports through its events, on its own threads.
#[derive(Default)]
struct Events {
    error: Mutex<Option<VideoError>>,
    ended: AtomicBool,
    waiting: AtomicBool,
    seeking: AtomicBool,
    /// A frame newer than the last one copied is ready.
    due: AtomicBool,
    closed: AtomicBool,
    /// The adaptive source once its manifest is read, and the pin it is to honour.
    adaptive: Mutex<AdaptiveState>,
    /// The page asked it to play: a source adopted later starts playing.
    wants_play: AtomicBool,
}

#[derive(Default)]
struct AdaptiveState {
    source: Option<AdaptiveMediaSource>,
    pin: Option<u32>,
    /// The chosen variant's media playlist; Some means a fixed rendition is active.
    variant: Option<String>,
    /// Position to restore once a replacement source is attached.
    resume_at: Option<f64>,
}

impl Events {
    fn fail(&self, error: VideoError) {
        log::debug!(target: "lingxia_view", "video failed: {} {}", error.code, error.message);
        *self.error.lock().unwrap_or_else(|p| p.into_inner()) = Some(error);
    }
}

/// Bounds `source` to the bitrate nearest `pin`, which it returns, or lifts its bounds with `None`.
fn bound(source: &AdaptiveMediaSource, pin: Option<u32>) -> windows::core::Result<Option<u32>> {
    source.SetDesiredMinBitrate(None::<&IReference<u32>>)?;
    source.SetDesiredMaxBitrate(None::<&IReference<u32>>)?;
    let Some(pin) = pin else {
        return Ok(None);
    };
    let available = source.AvailableBitrates()?;
    let nearest = (0..available.Size()?)
        .filter_map(|i| available.GetAt(i).ok())
        .min_by_key(|bitrate| bitrate.abs_diff(pin))
        .unwrap_or(pin);
    let value = reference(nearest)?;
    source.SetDesiredMaxBitrate(&value)?;
    source.SetDesiredMinBitrate(&value)?;
    Ok(Some(nearest))
}

/// The texture the player copies a frame into, as the player sees it, and the one the CPU reads.
struct Target {
    size: [u32; 2],
    drawn: ID3D11Texture2D,
    surface: IDirect3DSurface,
    read: ID3D11Texture2D,
}

struct Video {
    player: MediaPlayer,
    session: MediaPlaybackSession,
    events: Arc<Events>,
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    target: Option<Target>,
    /// Rewritten each frame: wgpu orders the write after draws that read the last one.
    texture: Option<(wgpu::Texture, [u32; 2])>,
    rate: f32,
    /// The page asked it to play; it reads as playing while it opens or buffers.
    playing: Cell<bool>,
    looped: Cell<bool>,
    /// Where a pause stopped the clock: the session's position runs on for a few frames.
    paused_at: Cell<Option<f64>>,
    master: String,
}

// SAFETY: the media player is agile and the D3D11 device multithread-protected; the registry
// calls one player from one thread at a time.
unsafe impl Send for Video {}

impl Video {
    fn open(url: &str) -> windows::core::Result<Self> {
        join_mta();
        // SAFETY: plain D3D11 creation; every out-pointer is checked.
        let (device, context) = unsafe {
            let (mut device, mut context) = (None, None);
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )?;
            let device: ID3D11Device = device.ok_or_else(windows::core::Error::empty)?;
            let context: ID3D11DeviceContext = context.ok_or_else(windows::core::Error::empty)?;
            // The player's frame copies and this player's reads share the immediate context.
            let _ = device
                .cast::<ID3D11Multithread>()?
                .SetMultithreadProtected(true);
            (device, context)
        };
        let events = Arc::new(Events::default());
        let player = MediaPlayer::new()?;
        player.SetIsVideoFrameServerEnabled(true)?;
        // Paused on the first frame until the page's props say play.
        player.SetAutoPlay(false)?;
        let session = player.PlaybackSession()?;
        let on = |f: fn(&Events)| {
            let events = events.clone();
            TypedEventHandler::<MediaPlayer, IInspectable>::new(move |_, _| {
                f(&events);
                Ok(())
            })
        };
        player.VideoFrameAvailable(&on(|e| e.due.store(true, Ordering::Release)))?;
        player.MediaEnded(&on(|e| e.ended.store(true, Ordering::Release)))?;
        let wants_play = events.clone();
        player.MediaOpened(&TypedEventHandler::<MediaPlayer, IInspectable>::new(
            move |sender: Ref<MediaPlayer>, _: Ref<IInspectable>| {
                if wants_play.closed.load(Ordering::Acquire) {
                    return Ok(());
                }
                // A play asked before the source finished opening can be dropped.
                if wants_play.wants_play.load(Ordering::Acquire)
                    && let Some(player) = sender.as_ref()
                {
                    let _ = player.Play();
                }
                Ok(())
            },
        ))?;
        let failed = events.clone();
        player.MediaFailed(
            &TypedEventHandler::<MediaPlayer, MediaPlayerFailedEventArgs>::new(
                move |_, args: Ref<MediaPlayerFailedEventArgs>| {
                    if let Some(args) = args.as_ref() {
                        failed.fail(player_error(
                            args.Error()?,
                            args.ExtendedErrorCode()?,
                            &args.ErrorMessage()?.to_string(),
                        ));
                    }
                    Ok(())
                },
            ),
        )?;
        let on_session = |f: fn(&Events)| {
            let events = events.clone();
            TypedEventHandler::<MediaPlaybackSession, IInspectable>::new(move |_, _| {
                f(&events);
                Ok(())
            })
        };
        session.BufferingStarted(&on_session(|e| e.waiting.store(true, Ordering::Release)))?;
        session.BufferingEnded(&on_session(|e| e.waiting.store(false, Ordering::Release)))?;
        session.SeekCompleted(&on_session(|e| {
            e.seeking.store(false, Ordering::Release);
            // A paused seek's frame comes with no frame event of its own.
            e.due.store(true, Ordering::Release);
        }))?;
        if is_adaptive(url) {
            open_adaptive(&player, &events, url)?;
        } else {
            let uri = Uri::CreateUri(&HSTRING::from(url))?;
            player.SetSource(&MediaSource::CreateFromUri(&uri)?)?;
        }
        Ok(Self {
            player,
            session,
            events,
            device,
            context,
            target: None,
            texture: None,
            rate: 1.0,
            playing: Cell::new(false),
            looped: Cell::new(false),
            paused_at: Cell::new(None),
            master: url.to_owned(),
        })
    }

    fn target(&mut self, size: [u32; 2]) -> windows::core::Result<&Target> {
        if self.target.as_ref().is_none_or(|t| t.size != size) {
            let mut desc = D3D11_TEXTURE2D_DESC {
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
            };
            let (mut drawn, mut read) = (None, None);
            // SAFETY: descriptions of plain 2D textures on this player's device.
            let surface = unsafe {
                self.device.CreateTexture2D(&desc, None, Some(&mut drawn))?;
                desc.Usage = D3D11_USAGE_STAGING;
                desc.BindFlags = 0;
                desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
                self.device.CreateTexture2D(&desc, None, Some(&mut read))?;
                let drawn = drawn.as_ref().ok_or_else(windows::core::Error::empty)?;
                CreateDirect3D11SurfaceFromDXGISurface(&drawn.cast::<IDXGISurface>()?)?
                    .cast::<IDirect3DSurface>()?
            };
            self.target = Some(Target {
                size,
                drawn: drawn.ok_or_else(windows::core::Error::empty)?,
                surface,
                read: read.ok_or_else(windows::core::Error::empty)?,
            });
        }
        Ok(self.target.as_ref().expect("made above"))
    }

    fn frame(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> windows::core::Result<Option<(wgpu::Texture, [u16; 2])>> {
        if !self.events.due.swap(false, Ordering::AcqRel) {
            return Ok(None);
        }
        let width = self.session.NaturalVideoWidth()?;
        let height = self.session.NaturalVideoHeight()?;
        if width == 0 || height == 0 || width > u32::from(u16::MAX) || height > u32::from(u16::MAX)
        {
            return Ok(None);
        }
        let size = [width, height];
        let player = self.player.clone();
        let context = self.context.clone();
        let target = self.target(size)?;
        let (drawn, read) = (target.drawn.clone(), target.read.clone());
        if let Err(error) = player.CopyFrameToVideoSurface(&target.surface) {
            // No frame decoded yet: the next frame event brings one.
            log::debug!(target: "lingxia_view", "video frame copy: {error}");
            return Ok(None);
        }
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        // SAFETY: textures of this player's device; the mapping is read before it is released.
        unsafe {
            context.CopyResource(&read, &drawn);
            context.Map(&read, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
        }
        let texture = match &self.texture {
            Some((texture, at)) if *at == size => texture.clone(),
            _ => {
                let texture = device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("LingXia video frame"),
                    size: wgpu::Extent3d {
                        width,
                        height,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Bgra8Unorm,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                    view_formats: &[],
                    texture_binding_view_dimension: None,
                });
                self.texture = Some((texture.clone(), size));
                texture
            }
        };
        // SAFETY: the mapping holds `RowPitch` bytes for each of `height` rows until unmapped.
        let bytes = unsafe {
            std::slice::from_raw_parts(
                mapped.pData.cast::<u8>(),
                mapped.RowPitch as usize * height as usize,
            )
        };
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            bytes,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(mapped.RowPitch),
                rows_per_image: Some(height),
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        // SAFETY: the mapping made above.
        unsafe { context.Unmap(&read, 0) };
        Ok(Some((texture, [width as u16, height as u16])))
    }

    fn ended(&self) -> bool {
        !self.looped.get() && self.events.ended.load(Ordering::Acquire)
    }

    fn play(&self) {
        if self.ended() {
            let _ = self.session.SetPosition(span(0.0));
        }
        self.events.ended.store(false, Ordering::Release);
        self.paused_at.set(None);
        self.playing.set(true);
        self.events.wants_play.store(true, Ordering::Release);
        let _ = self.player.Play();
    }

    fn pause(&self) {
        if self.playing.get() {
            let now = self.session.Position().map(seconds).unwrap_or_default();
            self.paused_at.set(Some(now));
        }
        self.playing.set(false);
        self.events.wants_play.store(false, Ordering::Release);
        let _ = self.player.Pause();
    }

    fn seek(&self, to: f64) {
        self.events.ended.store(false, Ordering::Release);
        self.events.seeking.store(true, Ordering::Release);
        self.paused_at.set(None);
        let _ = self.session.SetPosition(span(to));
        // A source still opening applies the seek once it is attached.
        if let Ok(mut adaptive) = self.events.adaptive.lock() {
            adaptive.resume_at = Some(to);
        }
    }

    fn renditions(&self) -> Vec<hls::Rendition> {
        manifests().get(&self.master).cloned().unwrap_or_default()
    }

    fn set_rate(&mut self, rate: f32) {
        self.rate = rate;
        let _ = self.session.SetPlaybackRate(f64::from(rate));
    }

    fn position(&self) -> f64 {
        match self.paused_at.get() {
            Some(at) if !self.playing.get() => at,
            _ => self.session.Position().map(seconds).unwrap_or_default(),
        }
    }

    /// Seconds ready past `now`.
    fn buffered_ahead(&self, now: f64) -> f64 {
        let Ok(ranges) = self.session.GetBufferedRanges() else {
            return 0.0;
        };
        (0..ranges.Size().unwrap_or(0))
            .filter_map(|i| ranges.GetAt(i).ok())
            .map(|range| (seconds(range.Start), seconds(range.End)))
            .find(|(start, end)| *start <= now + 0.05 && now <= *end)
            .map_or(0.0, |(_, end)| end - now)
    }
}

/// Reads the manifest at `url` into an adaptive source the player takes once it is made.
fn open_adaptive(
    player: &MediaPlayer,
    events: &Arc<Events>,
    url: &str,
) -> windows::core::Result<()> {
    let uri = Uri::CreateUri(&HSTRING::from(url))?;
    let (player, events) = (player.clone(), events.clone());
    AdaptiveMediaSource::CreateFromUriAsync(&uri)?.when(move |result| {
        join_mta();
        if let Err(error) = adopt(&player, &events, result) {
            events.fail(VideoError::new("VIDEO_FORMAT", error.message()));
        }
    })
}

/// Plays the adaptive source the manifest read made, under the pin already asked for.
fn adopt(
    player: &MediaPlayer,
    events: &Events,
    result: windows::core::Result<
        windows::Media::Streaming::Adaptive::AdaptiveMediaSourceCreationResult,
    >,
) -> windows::core::Result<()> {
    let result = result?;
    let status = result.Status()?;
    if status != AdaptiveMediaSourceCreationStatus::Success {
        let hresult = result.ExtendedError().unwrap_or_default();
        events.fail(manifest_error(status, hresult));
        return Ok(());
    }
    if events.closed.load(Ordering::Acquire) {
        return Ok(());
    }
    let source = result.MediaSource()?;
    source.PlaybackBitrateChanged(&TypedEventHandler::<
        AdaptiveMediaSource,
        AdaptiveMediaSourcePlaybackBitrateChangedEventArgs,
    >::new(|_, args| {
        if let Some(args) = args.as_ref() {
            log::debug!(target: "lingxia_view", "video bitrate {} -> {}", args.OldValue()?, args.NewValue()?);
        }
        Ok(())
    }))?;
    source.DownloadCompleted(&TypedEventHandler::<
        AdaptiveMediaSource,
        AdaptiveMediaSourceDownloadCompletedEventArgs,
    >::new(|_, args| {
        if let Some(args) = args.as_ref()
            && args.ResourceType()? == AdaptiveMediaSourceResourceType::MediaSegment
        {
            let stats = args.Statistics()?;
            let last = stats
                .TimeToLastByteReceived()
                .and_then(|t| t.Value())
                .map(seconds)
                .unwrap_or_default();
            let bytes = stats.ContentBytesReceivedCount()?;
            log::debug!(
                target: "lingxia_view",
                "video segment {bytes} B in {:.0} ms ({:.0} kbit/s)",
                last * 1e3,
                if last > 0.0 { bytes as f64 * 8.0 / last / 1e3 } else { 0.0 },
            );
        }
        Ok(())
    }))?;
    let mut adaptive = events.adaptive.lock().unwrap_or_else(|p| p.into_inner());
    if adaptive.variant.is_some() {
        return Ok(());
    }
    // A concurrent quality choice must either set the initial bitrate or see
    // the installed source and restart it. Otherwise the first segment plays on Auto.
    if let Some(nearest) = bound(&source, adaptive.pin)? {
        source.SetInitialBitrate(nearest)?;
    }
    player.SetSource(&MediaSource::CreateFromAdaptiveMediaSource(&source)?)?;
    adaptive.source = Some(source);
    let resume_at = adaptive.resume_at.take();
    drop(adaptive);
    if let Some(at) = resume_at
        && let Ok(session) = player.PlaybackSession()
    {
        let _ = session.SetPosition(span(at));
    }
    if events.wants_play.load(Ordering::Acquire) {
        player.Play()?;
    }
    Ok(())
}

const NOT_FOUND: [u32; 3] = [0x8007_0002, 0x8007_0003, 0x8019_0194];

fn player_error(
    error: MediaPlayerError,
    hresult: windows::core::HRESULT,
    message: &str,
) -> VideoError {
    let code = hresult.0 as u32;
    let kind = if NOT_FOUND.contains(&code) {
        "VIDEO_NOT_FOUND"
    } else if error == MediaPlayerError::NetworkError {
        "VIDEO_NETWORK"
    } else if error == MediaPlayerError::DecodingError {
        "VIDEO_DECODE"
    } else {
        "VIDEO_FORMAT"
    };
    let message = if message.is_empty() {
        windows::core::Error::from_hresult(hresult).message()
    } else {
        message.to_owned()
    };
    VideoError::new(kind, format!("{message} ({code:#010x})"))
}

fn manifest_error(
    status: AdaptiveMediaSourceCreationStatus,
    hresult: windows::core::HRESULT,
) -> VideoError {
    let code = hresult.0 as u32;
    let kind = if NOT_FOUND.contains(&code) {
        "VIDEO_NOT_FOUND"
    } else if status == AdaptiveMediaSourceCreationStatus::ManifestDownloadFailure {
        "VIDEO_NETWORK"
    } else {
        "VIDEO_FORMAT"
    };
    VideoError::new(
        kind,
        format!("adaptive manifest: status {} ({code:#010x})", status.0),
    )
}

impl Drop for Video {
    fn drop(&mut self) {
        self.events.closed.store(true, Ordering::Release);
        let _ = self.player.Close();
    }
}

impl Player for Video {
    fn has_new(&self) -> bool {
        self.events.due.load(Ordering::Acquire)
    }

    fn next_frame(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> Result<Option<(wgpu::Texture, [u16; 2])>, String> {
        join_mta();
        self.frame(device, queue).map_err(|error| error.to_string())
    }

    fn apply(&mut self, settings: &Settings, previous: Option<&Settings>) {
        join_mta();
        let changed =
            |field: fn(&Settings) -> f32| previous.is_none_or(|p| field(p) != field(settings));
        if changed(|s| f32::from(u8::from(s.looped))) {
            self.looped.set(settings.looped);
            let _ = self.player.SetIsLoopingEnabled(settings.looped);
        }
        if changed(|s| f32::from(u8::from(s.muted))) {
            let _ = self.player.SetIsMuted(settings.muted);
        }
        if changed(|s| s.volume) {
            let _ = self.player.SetVolume(f64::from(settings.volume));
        }
        if changed(|s| s.rate) {
            self.set_rate(settings.rate);
        }
        if changed(|s| f32::from(u8::from(s.paused))) {
            if settings.paused {
                self.pause();
            } else {
                self.play();
            }
        }
    }

    fn command(&mut self, op: &VideoOp) -> Result<(), VideoError> {
        join_mta();
        match *op {
            VideoOp::Play => self.play(),
            VideoOp::Pause => self.pause(),
            VideoOp::Seek(seconds) => self.seek(seconds),
            VideoOp::SetMuted(muted) => {
                let _ = self.player.SetIsMuted(muted);
            }
            VideoOp::SetVolume(volume) => {
                let _ = self.player.SetVolume(f64::from(volume));
            }
            VideoOp::SetRate(rate) => self.set_rate(rate),
            // The registry reopens the source and switches files.
            VideoOp::Retry | VideoOp::SetQuality(_) => {}
        }
        Ok(())
    }

    fn qualities(&self) -> Vec<String> {
        self.renditions().into_iter().map(|r| r.label).collect()
    }

    /// Auto only lifts the adaptive source's bitrate bounds while that source is
    /// the playing one. Leaving a fixed variant source replaces it, which needs
    /// the second-player switch or the picture would blank while the item reloads.
    fn quality_in_place(&self, label: Option<&str>) -> bool {
        label.is_none()
            && self
                .events
                .adaptive
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .variant
                .is_none()
    }

    fn set_quality(&mut self, label: Option<&str>) -> Result<(), VideoError> {
        join_mta();
        if label.is_none() {
            let (variant, source) = {
                let mut adaptive = self
                    .events
                    .adaptive
                    .lock()
                    .unwrap_or_else(|p| p.into_inner());
                if adaptive.variant.is_none() {
                    adaptive.pin = None;
                    (None, adaptive.source.clone())
                } else {
                    (adaptive.variant.clone(), None)
                }
            };
            if variant.is_none() {
                if let Some(source) = source {
                    bound(&source, None)
                        .map_err(|error| VideoError::new("VIDEO_NO_PLAYER", error.message()))?;
                }
                return Ok(());
            }
        }
        let (pin, variant) = match label {
            None => (None, None),
            Some(label) => {
                let rendition = self
                    .renditions()
                    .into_iter()
                    .find(|r| r.label == label)
                    .ok_or_else(|| {
                        VideoError::new("VIDEO_SOURCE", format!("no rendition {label}"))
                    })?;
                (
                    Some(rendition.bandwidth),
                    Some(hls::resolve(&self.master, &rendition.uri)),
                )
            }
        };
        let at = self.position();
        {
            let mut adaptive = self
                .events
                .adaptive
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            adaptive.pin = pin;
            adaptive.variant = variant.clone();
            adaptive.source = None;
            adaptive.resume_at = (at >= 0.05).then_some(at);
        }
        self.player
            .SetSource(None::<&windows::Media::Playback::IMediaPlaybackSource>)
            .map_err(|error| VideoError::new("VIDEO_NO_PLAYER", error.message()))?;
        if let Some(url) = variant {
            let uri = Uri::CreateUri(&HSTRING::from(url))
                .map_err(|error| VideoError::new("VIDEO_SOURCE", error.message()))?;
            let source = MediaSource::CreateFromUri(&uri)
                .map_err(|error| VideoError::new("VIDEO_SOURCE", error.message()))?;
            self.player
                .SetSource(&source)
                .map_err(|error| VideoError::new("VIDEO_NO_PLAYER", error.message()))?;
            return Ok(());
        }
        // Auto: return to the adaptive master. If a manifest fetch already exists
        // (pinned before playback), resetting the variant lets adopt install it.
        open_adaptive(&self.player, &self.events, &self.master)
            .map_err(|error| VideoError::new("VIDEO_NO_PLAYER", error.message()))
    }

    fn status(&self) -> Status {
        join_mta();
        let duration = self.session.NaturalDuration().map(seconds).unwrap_or(0.0);
        let current_time = self.position();
        let ended = self.ended();
        let state = self
            .session
            .PlaybackState()
            .unwrap_or(MediaPlaybackState::None);
        Status {
            current_time,
            duration: (duration.is_finite() && duration > 0.0).then_some(duration),
            paused: !self.playing.get() || ended,
            ended,
            // A play waits on the manifest, the open and any stall alike.
            buffering: self.events.waiting.load(Ordering::Acquire)
                || (self.playing.get()
                    && !ended
                    && [
                        MediaPlaybackState::None,
                        MediaPlaybackState::Opening,
                        MediaPlaybackState::Buffering,
                    ]
                    .contains(&state)),
            seeking: self.events.seeking.load(Ordering::Acquire),
            buffered_ahead: self.buffered_ahead(current_time),
            playback_rate: self.rate,
            volume: self.player.Volume().unwrap_or(1.0) as f32,
            muted: self.player.IsMuted().unwrap_or(false),
            error: self
                .events
                .error
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .clone(),
            ..Status::default()
        }
    }
}
