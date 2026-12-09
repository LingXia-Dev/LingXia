//! Pushed video/audio stream provider contract, page-scoped `lx-stream://` registry,
//! concurrency permits, and `FrameSink`.
use lingxia_error::Error;
pub use lingxia_platform::traits::stream_decoder::{
    AudioCodec, AudioFrame, AudioStreamConfig, VideoCodec, VideoFormat, VideoFrame,
    VideoStreamConfig, VideoStreamDecoderHandle,
};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;
use std::hash::{BuildHasher, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

/// URL scheme for page-scoped pushed video streams; only `<video>` resolves it.
pub const STREAM_SCHEME: &str = "lx-stream://";

/// Synchronous stream metadata returned by [`StreamProvider::describe`] before connecting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamMeta {
    pub live: bool,
    pub duration_ms: Option<u64>,
    pub supports_rate: bool,
}

impl Default for StreamMeta {
    fn default() -> Self {
        Self {
            live: true,
            duration_ms: None,
            supports_rate: false,
        }
    }
}

/// Parameters passed to [`StreamProvider::start`] when a `<video>` opens a stream.
#[derive(Debug, Clone)]
pub struct StreamStartRequest {
    pub params: Value,
    pub credentials: Option<Value>,
    /// Resume position for non-live playback after pause/disconnect, in milliseconds.
    pub start_position_ms: Option<u64>,
}

#[derive(Debug, Clone)]
pub struct StreamError {
    pub code: &'static str,
    pub message: String,
    pub recoverable: bool,
    pub closed: bool,
}

impl StreamError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            code: "VIDEO_SOURCE",
            message: message.into(),
            recoverable: false,
            closed: false,
        }
    }

    pub fn with_code(code: &'static str, message: impl Into<String>, recoverable: bool) -> Self {
        Self {
            code,
            message: message.into(),
            recoverable,
            closed: false,
        }
    }

    pub fn busy(message: impl Into<String>) -> Self {
        Self::with_code("VIDEO_BUSY", message, true)
    }

    pub fn not_granted(message: impl Into<String>, recoverable: bool) -> Self {
        Self::with_code("VIDEO_NOT_GRANTED", message, recoverable)
    }

    /// Returned by [`FrameSink`] when the owning session has been stopped or superseded so
    /// provider read loops exit immediately instead of leaking zombie connections.
    pub fn closed() -> Self {
        Self {
            code: "VIDEO_SOURCE",
            message: "stream sink closed".into(),
            recoverable: false,
            closed: true,
        }
    }

    pub fn is_closed(&self) -> bool {
        self.closed
    }

    /// Formats `"CODE: message"` (or `"CODE(recoverable): message"` when recoverable on a non-default code).
    pub fn formatted(&self) -> String {
        let tag = if self.recoverable && !matches!(self.code, "VIDEO_NETWORK" | "VIDEO_BUSY") {
            format!("{}(recoverable)", self.code)
        } else {
            self.code.to_owned()
        };
        if self.message.starts_with(self.code) {
            self.message.clone()
        } else {
            format!("{tag}: {}", self.message)
        }
    }
}

impl fmt::Display for StreamError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.formatted())
    }
}

impl std::error::Error for StreamError {}

impl From<Error> for StreamError {
    fn from(err: Error) -> Self {
        StreamError::new(err.to_string())
    }
}

/// One open connection. Pause and seek stop it and start a new one at the new position, so a
/// provider implements only connecting and disconnecting.
pub trait StreamSession: Send + Sync {
    /// Disconnects; nothing may be pushed after it returns.
    fn stop(&self) -> Result<(), StreamError>;
    fn set_playback_rate(&self, _rate: f64) -> Result<(), StreamError> {
        Err(StreamError::with_code(
            "VIDEO_UNSUPPORTED",
            "playback rate changes are not supported by this stream",
            false,
        ))
    }
}

pub trait StreamProvider: Send + Sync {
    fn name(&self) -> &'static str;

    /// Synchronously validates `params` and reports static metadata without touching the network.
    fn describe(&self, params: &Value) -> Result<StreamMeta, StreamError>;

    /// Global concurrent session cap for this provider (e.g. camera connection slots).
    fn max_sessions(&self) -> Option<usize> {
        None
    }

    /// Starts streaming into `sink`. A recording starts at the last keyframe at or before
    /// `start_position_ms` and stamps every frame with its time on the recording's own timeline,
    /// which is what the player shows as its position.
    fn start(
        &self,
        req: StreamStartRequest,
        sink: FrameSink,
    ) -> Result<Box<dyn StreamSession>, StreamError>;
}

type ErrorReporter = Arc<dyn Fn(&'static str, String, bool) + Send + Sync>;

#[derive(Clone)]
pub struct FrameSink {
    decoder: Arc<dyn VideoStreamDecoderHandle>,
    epoch_token: Option<Arc<AtomicU64>>,
    epoch: u64,
    stale_logged: Arc<std::sync::atomic::AtomicBool>,
    /// Set by `configure_audio`: whether the decoder takes the 8 kHz mono PCM G.711 decodes to.
    g711_ready: Arc<std::sync::atomic::AtomicBool>,
    duration_reporter: Option<Arc<dyn Fn(u64) + Send + Sync>>,
    ended_reporter: Option<Arc<dyn Fn() + Send + Sync>>,
    error_reporter: Option<ErrorReporter>,
}

impl FrameSink {
    pub(crate) fn from_arc_with_epoch(
        decoder: Arc<dyn VideoStreamDecoderHandle>,
        epoch_token: Arc<AtomicU64>,
        epoch: u64,
    ) -> Self {
        Self {
            decoder,
            epoch_token: Some(epoch_token),
            epoch,
            stale_logged: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            g711_ready: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            duration_reporter: None,
            ended_reporter: None,
            error_reporter: None,
        }
    }

    pub(crate) fn with_duration_reporter<F>(mut self, reporter: F) -> Self
    where
        F: Fn(u64) + Send + Sync + 'static,
    {
        self.duration_reporter = Some(Arc::new(reporter));
        self
    }

    pub(crate) fn with_ended_reporter<F>(mut self, reporter: F) -> Self
    where
        F: Fn() + Send + Sync + 'static,
    {
        self.ended_reporter = Some(Arc::new(reporter));
        self
    }

    pub(crate) fn with_error_reporter<F>(mut self, reporter: F) -> Self
    where
        F: Fn(&'static str, String, bool) + Send + Sync + 'static,
    {
        self.error_reporter = Some(Arc::new(reporter));
        self
    }

    pub fn is_closed(&self) -> bool {
        self.epoch_token
            .as_ref()
            .is_some_and(|token| token.load(Ordering::Acquire) != self.epoch)
    }

    fn ensure_current(&self, op: &'static str) -> Result<(), StreamError> {
        let Some(token) = &self.epoch_token else {
            return Ok(());
        };
        let current = token.load(Ordering::Acquire);
        if current == self.epoch {
            return Ok(());
        }
        if self
            .stale_logged
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
        {
            log::debug!(
                "FrameSink closed on {}: sink_epoch={} current_epoch={}",
                op,
                self.epoch,
                current
            );
        }
        Err(StreamError::closed())
    }

    /// A decoder failure ends the session for the player too, so a provider that only returns on
    /// error still leaves the page an error to show rather than an endless spinner.
    fn decoded(&self, result: Result<(), Error>) -> Result<(), StreamError> {
        result.map_err(|err| {
            let err = StreamError::with_code("VIDEO_DECODE", err.to_string(), true);
            if let Some(reporter) = &self.error_reporter {
                reporter(err.code, err.message.clone(), err.recoverable);
            }
            err
        })
    }

    pub fn configure_video(&self, config: VideoStreamConfig) -> Result<(), StreamError> {
        self.ensure_current("configure_video")?;
        self.decoded(self.decoder.configure_video(config))
    }

    pub fn configure_audio(&self, config: AudioStreamConfig) -> Result<(), StreamError> {
        self.ensure_current("configure_audio")?;
        let g711 = config.codec == AudioCodec::PcmS16le
            && config.sample_rate == Some(8000)
            && config.channels.unwrap_or(1) == 1;
        self.decoded(self.decoder.configure_audio(config))?;
        self.g711_ready.store(g711, Ordering::Release);
        Ok(())
    }

    pub fn push_video(&self, frame: VideoFrame) -> Result<(), StreamError> {
        self.ensure_current("push_video")?;
        self.decoded(self.decoder.push_video(frame))
    }

    pub fn push_audio(&self, frame: AudioFrame) -> Result<(), StreamError> {
        self.ensure_current("push_audio")?;
        self.decoded(self.decoder.push_audio(frame))
    }

    fn push_g711(&self, pcm: Vec<u8>, dts_ms: u64, pts_ms: u64) -> Result<(), StreamError> {
        if !self.g711_ready.load(Ordering::Acquire) {
            return Err(StreamError::with_code(
                "VIDEO_SOURCE",
                "G.711 needs audio configured as PCM s16le, 8000 Hz, mono",
                false,
            ));
        }
        self.push_audio(AudioFrame {
            data: pcm,
            dts_ms,
            pts_ms,
        })
    }

    /// Decodes G.711 A-law to 16-bit little-endian PCM in Rust and pushes it to the audio decoder.
    pub fn push_g711_alaw(&self, data: &[u8], dts_ms: u64, pts_ms: u64) -> Result<(), StreamError> {
        self.push_g711(crate::g711::decode_alaw_to_pcm_s16le(data), dts_ms, pts_ms)
    }

    /// Decodes G.711 u-law to 16-bit little-endian PCM in Rust and pushes it to the audio decoder.
    pub fn push_g711_ulaw(&self, data: &[u8], dts_ms: u64, pts_ms: u64) -> Result<(), StreamError> {
        self.push_g711(crate::g711::decode_ulaw_to_pcm_s16le(data), dts_ms, pts_ms)
    }

    pub fn report_duration_ms(&self, duration_ms: u64) {
        if duration_ms == 0 || self.ensure_current("report_duration_ms").is_err() {
            return;
        }
        if let Some(reporter) = &self.duration_reporter {
            reporter(duration_ms);
        }
    }

    pub fn report_ended(&self) {
        if self.ensure_current("report_ended").is_err() {
            return;
        }
        if let Err(err) = self.decoder.end_of_stream() {
            log::debug!("stream decoder end_of_stream failed: {err}");
        }
        if let Some(reporter) = &self.ended_reporter {
            reporter();
        }
    }

    pub fn report_error(&self, code: &'static str, message: impl Into<String>, recoverable: bool) {
        if self.ensure_current("report_error").is_err() {
            return;
        }
        if let Some(reporter) = &self.error_reporter {
            reporter(code, message.into(), recoverable);
        }
    }
}

// ---------------------------------------------------------------------------
// Provider registry, per-lxapp authorization, and concurrency permits
// ---------------------------------------------------------------------------

type ProviderAuthorizer = Arc<dyn Fn(&str, &str) -> bool + Send + Sync>;

#[derive(Default)]
struct ProviderState {
    providers: HashMap<String, Arc<dyn StreamProvider>>,
    sessions: HashMap<String, Slots>,
    /// Explicit per-app allowlist; when non-empty, only listed `(app_id, provider)` pairs pass.
    allowlist: HashMap<String, HashSet<String>>,
    authorizer: Option<ProviderAuthorizer>,
}

/// A provider's taken session slots: `open` ones count against `max_sessions` when a player asks to
/// play; `closing` ones are stopping connections that a new one waits out before it connects.
#[derive(Default)]
struct Slots {
    open: usize,
    closing: usize,
}

static PROVIDER_STATE: OnceLock<Mutex<ProviderState>> = OnceLock::new();
/// Signalled whenever a slot frees.
static SLOT_FREED: std::sync::Condvar = std::sync::Condvar::new();

fn provider_state() -> std::sync::MutexGuard<'static, ProviderState> {
    PROVIDER_STATE
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|p| p.into_inner())
}

/// Registers a host [`StreamProvider`]; duplicate provider names are rejected.
pub fn register_stream_provider(provider: Box<dyn StreamProvider>) -> Result<(), StreamError> {
    let name = provider.name().to_string();
    let mut state = provider_state();
    if state.providers.contains_key(&name) {
        return Err(StreamError::new(format!(
            "stream provider '{name}' is already registered"
        )));
    }
    state.providers.insert(name, provider.into());
    Ok(())
}

pub fn get_stream_provider(name: &str) -> Option<Arc<dyn StreamProvider>> {
    provider_state().providers.get(name).cloned()
}

/// Grants `app_id` permission to use `provider`. Once any allowlist entry is configured,
/// unlisted `(app_id, provider)` pairs are refused with `VIDEO_NOT_GRANTED`.
pub fn allow_stream_provider_for_app(app_id: &str, provider: &str) {
    provider_state()
        .allowlist
        .entry(app_id.to_owned())
        .or_default()
        .insert(provider.to_owned());
}

/// Installs a dynamic per-lxapp authorizer for stream providers.
pub fn set_stream_provider_authorizer(
    authorizer: impl Fn(&str, &str) -> bool + Send + Sync + 'static,
) {
    provider_state().authorizer = Some(Arc::new(authorizer));
}

pub fn is_stream_provider_allowed(app_id: &str, provider: &str) -> bool {
    let state = provider_state();
    if let Some(auth) = state.authorizer.clone() {
        // Host code may call back into this registry.
        drop(state);
        return auth(app_id, provider);
    }
    if state.allowlist.is_empty() {
        return true;
    }
    state
        .allowlist
        .get(app_id)
        .is_some_and(|allowed| allowed.contains(provider))
}

/// One taken session slot of `provider`; dropping it frees the slot.
#[derive(Debug)]
pub struct SessionPermit {
    provider: String,
    closing: bool,
}

impl SessionPermit {
    /// Its connection is stopping: other players may ask to play, and connect once it is gone.
    pub(crate) fn begin_closing(&mut self) {
        if self.closing {
            return;
        }
        self.closing = true;
        let mut state = provider_state();
        let slots = state.sessions.entry(self.provider.clone()).or_default();
        slots.open = slots.open.saturating_sub(1);
        slots.closing += 1;
    }
}

/// Waits until `provider`'s connections still closing leave room under `limit` for the open ones,
/// up to `timeout`.
pub(crate) fn wait_for_session_room(
    provider: &str,
    limit: usize,
    timeout: std::time::Duration,
) -> Result<(), StreamError> {
    let state = provider_state();
    let (_state, waited) = SLOT_FREED
        .wait_timeout_while(state, timeout, |state| {
            state
                .sessions
                .get(provider)
                .is_some_and(|slots| slots.open + slots.closing > limit)
        })
        .unwrap_or_else(|p| p.into_inner());
    if waited.timed_out() {
        return Err(StreamError::busy(format!(
            "stream provider '{provider}' is still closing an earlier session"
        )));
    }
    Ok(())
}

impl Drop for SessionPermit {
    fn drop(&mut self) {
        let mut state = provider_state();
        if let Some(slots) = state.sessions.get_mut(&self.provider) {
            let count = if self.closing {
                &mut slots.closing
            } else {
                &mut slots.open
            };
            *count = count.saturating_sub(1);
        }
        SLOT_FREED.notify_all();
    }
}

/// Takes a session slot for `provider`. Fails with a recoverable `VIDEO_BUSY` when
/// [`StreamProvider::max_sessions`] players are already playing it; slots still closing don't
/// count here, the new session waits for them before it connects.
pub fn try_acquire_session_permit(provider: &str) -> Result<SessionPermit, StreamError> {
    let Some(imp) = get_stream_provider(provider) else {
        return Err(StreamError::with_code(
            "VIDEO_NOT_FOUND",
            format!("unknown stream provider '{provider}'"),
            false,
        ));
    };
    // Host code, so asked outside the registry lock.
    let limit = imp.max_sessions();
    let mut state = provider_state();
    let slots = state.sessions.entry(provider.to_owned()).or_default();
    if let Some(limit) = limit
        && slots.open >= limit
    {
        return Err(StreamError::busy(format!(
            "stream provider '{provider}' reached its limit of {limit} concurrent session(s)"
        )));
    }
    slots.open += 1;
    Ok(SessionPermit {
        provider: provider.to_owned(),
        closing: false,
    })
}

// ---------------------------------------------------------------------------
// Page-scoped `lx-stream://<random-id>` registry
// ---------------------------------------------------------------------------

/// A resolved stream entry ready for a platform `<video>` player to open.
#[derive(Debug, Clone)]
pub struct ResolvedStream {
    pub id: String,
    pub provider: String,
    pub params: Value,
    pub credentials: Option<Value>,
    pub meta: StreamMeta,
    pub resume_position_ms: u64,
}

#[derive(Clone)]
struct PageStreamEntry {
    app_id: String,
    page_id: String,
    provider: String,
    canonical_params: String,
    params: Value,
    credentials: Option<Value>,
    meta: StreamMeta,
    resume_position_ms: u64,
}

#[derive(Default)]
struct StreamRegistry {
    by_id: HashMap<String, PageStreamEntry>,
    /// `(app_id, page_id, provider, canonical_params) -> id`
    dedup: HashMap<(String, String, String, String), String>,
}

static STREAM_REGISTRY: OnceLock<Mutex<StreamRegistry>> = OnceLock::new();

fn stream_registry() -> std::sync::MutexGuard<'static, StreamRegistry> {
    STREAM_REGISTRY
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|p| p.into_inner())
}

/// Produces a deterministic JSON string with sorted object keys for `params` deduplication.
pub fn canonical_json(value: &Value) -> String {
    fn write_canonical(value: &Value, out: &mut String) {
        match value {
            Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => {
                out.push_str(&value.to_string());
            }
            Value::Array(items) => {
                out.push('[');
                for (index, item) in items.iter().enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    write_canonical(item, out);
                }
                out.push(']');
            }
            Value::Object(map) => {
                let sorted: BTreeMap<&str, &Value> =
                    map.iter().map(|(k, v)| (k.as_str(), v)).collect();
                out.push('{');
                for (index, (k, v)) in sorted.into_iter().enumerate() {
                    if index > 0 {
                        out.push(',');
                    }
                    out.push_str(&serde_json::to_string(k).unwrap_or_default());
                    out.push(':');
                    write_canonical(v, out);
                }
                out.push('}');
            }
        }
    }
    let mut out = String::new();
    write_canonical(value, &mut out);
    out
}

fn random_stream_id() -> String {
    static SEQ: AtomicU64 = AtomicU64::new(1);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let s1 = std::collections::hash_map::RandomState::new();
    let s2 = std::collections::hash_map::RandomState::new();
    let mut h1 = s1.build_hasher();
    h1.write_u64(seq);
    let mut h2 = s2.build_hasher();
    h2.write_u64(seq.wrapping_mul(0x9e37_79b9_7f4a_7c15));
    format!("{:016x}{:016x}", h1.finish(), h2.finish())
}

/// Registers (or updates credentials for) a page-scoped stream source and returns an opaque
/// `"lx-stream://<random-id>"` URL.
///
/// Synchronously verifies provider registration, lxapp authorization, and `provider.describe`.
/// Never opens a network connection.
pub fn register_page_stream(
    app_id: &str,
    page_id: &str,
    provider_name: &str,
    params: Value,
    credentials: Option<Value>,
) -> Result<String, StreamError> {
    let provider = get_stream_provider(provider_name).ok_or_else(|| {
        StreamError::with_code(
            "VIDEO_NOT_FOUND",
            format!("unknown stream provider '{provider_name}'"),
            false,
        )
    })?;
    if !is_stream_provider_allowed(app_id, provider_name) {
        return Err(StreamError::not_granted(
            format!("lxapp '{app_id}' is not allowed to use stream provider '{provider_name}'"),
            false,
        ));
    }
    let meta = provider.describe(&params)?;
    let canonical = canonical_json(&params);
    let dedup_key = (
        app_id.to_owned(),
        page_id.to_owned(),
        provider_name.to_owned(),
        canonical.clone(),
    );
    let mut reg = stream_registry();
    if let Some(existing_id) = reg.dedup.get(&dedup_key).cloned() {
        if let Some(entry) = reg.by_id.get_mut(&existing_id) {
            if credentials.is_some() {
                entry.credentials = credentials;
            }
            entry.meta = meta;
        }
        return Ok(format!("{STREAM_SCHEME}{existing_id}"));
    }
    let id = random_stream_id();
    reg.dedup.insert(dedup_key, id.clone());
    reg.by_id.insert(
        id.clone(),
        PageStreamEntry {
            app_id: app_id.to_owned(),
            page_id: page_id.to_owned(),
            provider: provider_name.to_owned(),
            canonical_params: canonical,
            params,
            credentials,
            meta,
            resume_position_ms: 0,
        },
    );
    Ok(format!("{STREAM_SCHEME}{id}"))
}

/// Resolves an `"lx-stream://<id>"` URL, verifying that it belongs to `(app_id, page_id)`.
pub fn resolve_page_stream(
    app_id: &str,
    page_id: &str,
    url: &str,
) -> Result<ResolvedStream, StreamError> {
    let Some(id) = url.strip_prefix(STREAM_SCHEME) else {
        return Err(StreamError::new(format!("not a stream URL: {url}")));
    };
    let reg = stream_registry();
    let Some(entry) = reg.by_id.get(id) else {
        return Err(StreamError::with_code(
            "VIDEO_NOT_FOUND",
            "stream source does not exist or its page has unloaded",
            false,
        ));
    };
    if entry.app_id != app_id || entry.page_id != page_id {
        return Err(StreamError::not_granted(
            "stream source belongs to another page or lxapp",
            false,
        ));
    }
    Ok(ResolvedStream {
        id: id.to_owned(),
        provider: entry.provider.clone(),
        params: entry.params.clone(),
        credentials: entry.credentials.clone(),
        meta: entry.meta.clone(),
        resume_position_ms: entry.resume_position_ms,
    })
}

/// Looks up an already-authorized `lx-stream://<id>` URL (re-reading the latest rotated
/// `credentials` on every reconnect).
pub fn lookup_stream_url(url: &str) -> Option<ResolvedStream> {
    let id = url.strip_prefix(STREAM_SCHEME)?;
    let reg = stream_registry();
    let entry = reg.by_id.get(id)?;
    Some(ResolvedStream {
        id: id.to_owned(),
        provider: entry.provider.clone(),
        params: entry.params.clone(),
        credentials: entry.credentials.clone(),
        meta: entry.meta.clone(),
        resume_position_ms: entry.resume_position_ms,
    })
}

/// Persists a non-live stream's playback position so idle eviction, retry, or quality switch
/// resumes where playback left off.
pub fn set_stream_resume_position(url: &str, position_ms: u64) {
    let Some(id) = url.strip_prefix(STREAM_SCHEME) else {
        return;
    };
    let mut reg = stream_registry();
    if let Some(entry) = reg.by_id.get_mut(id)
        && !entry.meta.live
    {
        entry.resume_position_ms = position_ms;
    }
}

/// Releases all stream descriptors registered by `(app_id, page_id)` on page unload.
pub fn release_page_streams(app_id: &str, page_id: &str) {
    let mut reg = stream_registry();
    let dropped: Vec<(String, String, String)> = reg
        .by_id
        .iter()
        .filter(|(_, e)| e.app_id == app_id && e.page_id == page_id)
        .map(|(id, e)| (id.clone(), e.provider.clone(), e.canonical_params.clone()))
        .collect();
    for (id, provider, canonical) in dropped {
        reg.by_id.remove(&id);
        reg.dedup
            .remove(&(app_id.to_owned(), page_id.to_owned(), provider, canonical));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    struct DummyProvider {
        name: &'static str,
        max: Option<usize>,
    }

    struct DummySession;
    impl StreamSession for DummySession {
        fn stop(&self) -> Result<(), StreamError> {
            Ok(())
        }
    }

    impl StreamProvider for DummyProvider {
        fn name(&self) -> &'static str {
            self.name
        }

        fn describe(&self, params: &Value) -> Result<StreamMeta, StreamError> {
            if params.get("deviceId").is_none() {
                return Err(StreamError::new("missing deviceId"));
            }
            let live = params.get("streamType").and_then(Value::as_str) != Some("cloudRecording");
            Ok(StreamMeta {
                live,
                duration_ms: if live { None } else { Some(60_000) },
                supports_rate: !live,
            })
        }

        fn max_sessions(&self) -> Option<usize> {
            self.max
        }

        fn start(
            &self,
            _req: StreamStartRequest,
            _sink: FrameSink,
        ) -> Result<Box<dyn StreamSession>, StreamError> {
            Ok(Box::new(DummySession))
        }
    }

    #[test]
    fn canonical_dedup_rotates_credentials_and_enforces_page_scope() {
        let _ = register_stream_provider(Box::new(DummyProvider {
            name: "test-cam-dedup",
            max: Some(1),
        }));
        let url1 = register_page_stream(
            "app1",
            "page1",
            "test-cam-dedup",
            json!({"channelId": 1, "deviceId": "D1"}),
            Some(json!({"token": "t1"})),
        )
        .unwrap();
        // Same params in different key order + rotated token -> same src, updated credentials.
        let url2 = register_page_stream(
            "app1",
            "page1",
            "test-cam-dedup",
            json!({"deviceId": "D1", "channelId": 1}),
            Some(json!({"token": "t2"})),
        )
        .unwrap();
        assert_eq!(url1, url2);
        let resolved = resolve_page_stream("app1", "page1", &url1).unwrap();
        assert_eq!(resolved.credentials, Some(json!({"token": "t2"})));
        assert!(resolved.meta.live);

        // Another page cannot resolve it.
        let err = resolve_page_stream("app1", "page2", &url1).unwrap_err();
        assert_eq!(err.code, "VIDEO_NOT_GRANTED");

        // Concurrency permit enforces max_sessions = 1.
        let p1 = try_acquire_session_permit("test-cam-dedup").unwrap();
        let busy = try_acquire_session_permit("test-cam-dedup").unwrap_err();
        assert_eq!(busy.code, "VIDEO_BUSY");
        assert!(busy.recoverable);
        drop(p1);
        assert!(try_acquire_session_permit("test-cam-dedup").is_ok());

        // Page unload invalidates the src.
        release_page_streams("app1", "page1");
        let gone = resolve_page_stream("app1", "page1", &url1).unwrap_err();
        assert_eq!(gone.code, "VIDEO_NOT_FOUND");
    }
}
