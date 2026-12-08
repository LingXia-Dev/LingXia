use super::events::handle_player_event;
use super::stream::seek_stream_session_sync_shared;
use crate::i18n::{js_error, js_internal_error, js_invalid_parameter_error};
use lingxia_error::Error;
use lingxia_media::playback::StreamSession;
use lingxia_platform::Platform;
use lingxia_platform::subscription::TaskGuard;
use lingxia_platform::traits::prelude::*;
use lingxia_platform::traits::stream_decoder::VideoStreamDecoderHandle;
use lingxia_platform::traits::video_player::{VideoPlayerEvents, VideoPlayerHandle};
use lxapp::LxApp;
use rong::{JSContext, JSResult, js_class};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};

pub fn init(ctx: &JSContext) -> JSResult<()> {
    ctx.register_class::<JSVideoContext>()?;
    Ok(())
}

/// `page.video(name)`: a control handle for `page`'s native video component
/// with this id, or on a GPU page for the player of this `useVideo` name or
/// `<video id>`.
pub(crate) fn for_page(
    ctx: &JSContext,
    page: lxapp::PageInstance,
    name: String,
) -> JSResult<JSVideoContext> {
    JSVideoContext::create(ctx, page, name)
}

#[js_class(clone)]
pub struct JSVideoContext {
    pub(super) component_id: String,
    pub(super) player_handle: Arc<dyn VideoPlayerHandle>,
    pub(super) platform: Arc<Platform>,
    pub(super) shared: Arc<VideoContextSharedState>,
    /// Set on a GPU page: commands go to its View, which answers each one.
    pub(super) gpu: Option<GpuTarget>,
}

#[derive(Clone)]
pub(super) struct GpuTarget {
    pub(super) page: lxapp::PageInstance,
}

#[derive(Debug, Clone)]
pub(super) struct StreamSourceState {
    pub(super) provider: String,
    pub(super) params: Value,
}

pub(super) struct VideoContextSharedState {
    pub(super) platform: Arc<Platform>,
    pub(super) stream_session: Mutex<Option<Box<dyn StreamSession>>>,
    pub(super) stream_decoder: Mutex<Option<Arc<dyn VideoStreamDecoderHandle>>>,
    pub(super) stream_epoch: Arc<AtomicU64>,
    pub(super) last_stream_source: Mutex<Option<StreamSourceState>>,
    pub(super) stream_live: AtomicBool,
    pub(super) stream_paused: AtomicBool,
    pub(super) stream_duration_override_ms: AtomicU64,
    pub(super) last_stream_position_ms: AtomicU64,
    pub(super) play_requested: AtomicBool,
    pub(super) platform_playing: AtomicBool,
    pub(super) decoder_reset_pending: AtomicBool,
    /// The native event feed, while bound.
    events: Mutex<Option<TaskGuard>>,
    pub(super) last_stream_recovery_ms: AtomicU64,
    pub(super) stream_starting: AtomicBool,
    pub(super) seek_callback_registered: AtomicBool,
}

impl VideoContextSharedState {
    fn new(runtime: Arc<Platform>) -> Self {
        Self {
            platform: runtime,
            stream_session: Mutex::new(None),
            stream_decoder: Mutex::new(None),
            stream_epoch: Arc::new(AtomicU64::new(0)),
            last_stream_source: Mutex::new(None),
            stream_live: AtomicBool::new(false),
            stream_paused: AtomicBool::new(false),
            stream_duration_override_ms: AtomicU64::new(0),
            last_stream_position_ms: AtomicU64::new(0),
            play_requested: AtomicBool::new(false),
            platform_playing: AtomicBool::new(false),
            decoder_reset_pending: AtomicBool::new(false),
            events: Mutex::new(None),
            last_stream_recovery_ms: AtomicU64::new(0),
            stream_starting: AtomicBool::new(false),
            seek_callback_registered: AtomicBool::new(false),
        }
    }

    /// Feed the component's native events into this state once. A platform
    /// without player events leaves the context driving the player alone.
    fn bind_events(shared: &Arc<VideoContextSharedState>, component_id: &str) -> JSResult<()> {
        let mut guard = shared
            .events
            .lock()
            .map_err(|_| js_internal_error("Callback lock poisoned"))?;
        if guard.is_some() {
            return Ok(());
        }
        match shared.platform.player_events(component_id) {
            Ok(events) => {
                let shared_for_handler = shared.clone();
                let component_id = component_id.to_string();
                *guard = Some(events.for_each(move |event| {
                    handle_player_event(&shared_for_handler, &component_id, &event);
                }));
                Ok(())
            }
            Err(e) if e.is(lingxia_error::code::NOT_SUPPORTED) => Ok(()),
            Err(e) => Err(js_error(e)),
        }
    }

    /// Stop the native event feed; the next context binds it again.
    pub(super) fn unbind_events(&self) {
        let task = self.events.lock().ok().and_then(|mut guard| guard.take());
        drop(task);
    }
}

type VideoContextRegistryKey = (usize, String);

fn video_context_registry()
-> &'static Mutex<HashMap<VideoContextRegistryKey, Weak<VideoContextSharedState>>> {
    static REGISTRY: OnceLock<
        Mutex<HashMap<VideoContextRegistryKey, Weak<VideoContextSharedState>>>,
    > = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

fn shared_state_for(runtime: &Arc<Platform>, component_id: &str) -> Arc<VideoContextSharedState> {
    let key: VideoContextRegistryKey = (Arc::as_ptr(runtime) as usize, component_id.to_string());
    let mut guard = video_context_registry()
        .lock()
        .expect("VideoContext registry lock poisoned");

    guard.retain(|_, weak| weak.upgrade().is_some());

    if let Some(existing) = guard.get(&key).and_then(|weak| weak.upgrade()) {
        return existing;
    }

    let state = Arc::new(VideoContextSharedState::new(runtime.clone()));
    guard.insert(key, Arc::downgrade(&state));
    state
}

impl JSVideoContext {
    pub(super) fn create(
        ctx: &JSContext,
        page: lxapp::PageInstance,
        component_id: String,
    ) -> JSResult<Self> {
        let component_id = component_id.trim().to_string();
        if component_id.is_empty() {
            return Err(js_invalid_parameter_error("componentId required"));
        }

        let lxapp = LxApp::from_ctx(ctx)?;
        let runtime = lxapp.platform.clone();
        if page.renderer() == lxapp::PageRenderer::Gpu {
            return Ok(Self {
                shared: Arc::new(VideoContextSharedState::new(runtime.clone())),
                player_handle: Arc::new(
                    lingxia_platform::traits::video_player::VideoPlayerHandleImpl::new(|_| {
                        Err(Error::not_supported(
                            "a GPU page's player takes commands through its View",
                        ))
                    }),
                ),
                component_id,
                platform: runtime,
                gpu: Some(GpuTarget { page }),
            });
        }
        let shared = shared_state_for(&runtime, &component_id);
        VideoContextSharedState::bind_events(&shared, &component_id)?;
        let handle = runtime.bind_player(&component_id).map_err(js_error)?;

        // Register stream seek callback so FFI layer can trigger seek without depending on logic layer.
        // Only register once per shared state to avoid callback being lost when JSVideoContext is GC'd.
        if !shared.seek_callback_registered.swap(true, Ordering::AcqRel) {
            let shared_for_seek = shared.clone();
            let component_id_for_seek = component_id.clone();
            lingxia_media::playback::register_stream_seek_callback(
                &component_id,
                move |position| {
                    seek_stream_session_sync_shared(
                        &shared_for_seek,
                        &component_id_for_seek,
                        position,
                    )
                },
            );
        }

        Ok(Self {
            component_id,
            player_handle: handle.into(),
            platform: runtime,
            shared,
            gpu: None,
        })
    }
}
