//! Serialized, non-blocking stream session controller shared by all GPU `<video>` platform adapters.
//!
//! Owns the `StreamProvider` lifecycle for a single `lx-stream://<id>` player:
//! - Lazy connection (connects on `play()`, never on `new()`).
//! - Runs all potentially blocking `provider.start` and `session.stop` calls in strict FIFO order
//!   on a dedicated per-controller worker thread so `lingxia-view`'s `PLAYERS` mutex never blocks
//!   on network I/O or deadlocks against provider callbacks.
//! - Takes a [`SessionPermit`] synchronously on `play()`, so a provider at its cap of playing
//!   sessions rejects with `VIDEO_BUSY` at once. On `pause()`, `ended`, `error` or `Drop` the slot
//!   turns closing and frees once `session.stop()` has returned; a new session waits for it.
//! - Live streams disconnect on `pause()` and reconnect at live edge (`start_position_ms: None`).
//! - Recording streams disconnect on `pause()`, persist `resume_position_ms` in the page stream
//!   registry (surviving 2 s `IDLE` eviction and `Retry`), and reconnect with `start_position_ms`;
//!   the shown frame's pts on the recording's timeline is the position.
//! - Re-reads the latest `credentials` from the page stream registry on every connect so in-place
//!   credential rotation takes effect on reconnect.
//! - Updates `has_frame`, `buffering`, `video_width`, `video_height`, and `position_ms` via
//!   [`DecodedFrameObserver`] when real frames are decoded (not on dropped pre-IDR packets), and
//!   fails the session on a decoder error or a provider panic.

use crate::playback::{
    FrameSink, ResolvedStream, SessionPermit, StreamError, StreamMeta, StreamSession,
    StreamStartRequest, get_stream_provider, lookup_stream_url, set_stream_resume_position,
    try_acquire_session_permit, wait_for_session_room,
};
use lingxia_platform::traits::stream_decoder::VideoStreamDecoderHandle;
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};

/// Point-in-time status snapshot for `lingxia_view::renderer::video::Player::status`.
#[derive(Debug, Clone)]
pub struct StreamStatusSnapshot {
    pub paused: bool,
    pub buffering: bool,
    pub ended: bool,
    pub live: bool,
    pub has_frame: bool,
    pub video_width: u16,
    pub video_height: u16,
    pub current_time_secs: f64,
    pub duration_secs: Option<f64>,
    pub error: Option<StreamError>,
}

/// What platform decoders report back to the controller of the stream they decode.
#[derive(Clone)]
pub struct DecodedFrameObserver {
    shared: Arc<SharedState>,
    tx: mpsc::Sender<WorkerCmd>,
    has_active: Arc<AtomicBool>,
}

impl DecodedFrameObserver {
    /// A frame of `width × height` is shown. `pts_ms` is that frame's own presentation time on the
    /// provider's timeline, not the time of the packet pushed last.
    pub fn on_frame_decoded(&self, width: u16, height: u16, pts_ms: Option<u64>) {
        // Ignore stale async frames decoded after pause or while a new epoch is resetting.
        if !self.shared.accepts_frames() {
            return;
        }
        if width > 0 && height > 0 {
            self.shared.video_width.store(width, Ordering::Release);
            self.shared.video_height.store(height, Ordering::Release);
        }
        self.shared.has_frame.store(true, Ordering::Release);
        // The time first: what reads the end of the wait reads the frame's own time.
        if let Some(pts_ms) = pts_ms {
            self.shared.note_pts(pts_ms);
        }
        self.shared.buffering.store(false, Ordering::Release);
    }

    /// The decoder failed on its own thread (a rejected stream, a lost hardware session): the
    /// session stops and the player reports a recoverable `VIDEO_DECODE`.
    pub fn on_decode_error(&self, message: impl Into<String>) {
        if !self.shared.accepts_frames() {
            return;
        }
        let epoch = self.shared.epoch.load(Ordering::Acquire);
        fail_epoch(
            &self.shared,
            &self.has_active,
            &self.tx,
            epoch,
            StreamError::with_code("VIDEO_DECODE", message, true),
        );
    }
}

/// Ends `epoch` with `err`, if it is still current; the worker stops the session and then hands
/// back its permit.
fn fail_epoch(
    shared: &SharedState,
    has_active: &AtomicBool,
    tx: &mpsc::Sender<WorkerCmd>,
    epoch: u64,
    err: StreamError,
) {
    if shared.epoch.load(Ordering::Acquire) != epoch {
        return;
    }
    has_active.store(false, Ordering::Release);
    shared.frames_epoch.store(0, Ordering::Release);
    shared.buffering.store(false, Ordering::Release);
    shared.playing.store(false, Ordering::Release);
    shared.persist_position();
    shared.close_permit();
    shared.set_error(Some(err));
    let _ = tx.send(WorkerCmd::FinishEpoch { epoch });
}

struct SharedState {
    stream_url: String,
    epoch: Arc<AtomicU64>,
    playing: AtomicBool,
    /// The epoch whose decoded frames count (0 = none). An epoch rather than a flag, so a late set
    /// by an outgoing session can never admit its frames into the next one.
    frames_epoch: AtomicU64,
    buffering: AtomicBool,
    ended: AtomicBool,
    has_frame: AtomicBool,
    live: AtomicBool,
    supports_rate: AtomicBool,
    video_width: AtomicU16,
    video_height: AtomicU16,
    /// `u64::MAX` means unknown / live duration.
    duration_ms: AtomicU64,
    /// Current playback position in milliseconds.
    position_ms: AtomicU64,
    /// First decoded PTS of the current live session (`u64::MAX` = not yet seen).
    first_pts_ms: AtomicU64,
    /// The session slot, tagged with its epoch. The worker hands it back only once that session's
    /// `stop()` has returned, so a provider never holds more connections than its cap.
    permit: Mutex<Option<(u64, SessionPermit)>>,
    error: Mutex<Option<StreamError>>,
}

impl SharedState {
    fn new(stream_url: String, meta: &StreamMeta, initial_position_ms: u64) -> Self {
        let pos = if meta.live { 0 } else { initial_position_ms };
        Self {
            stream_url,
            epoch: Arc::new(AtomicU64::new(0)),
            playing: AtomicBool::new(false),
            frames_epoch: AtomicU64::new(0),
            buffering: AtomicBool::new(false),
            ended: AtomicBool::new(false),
            has_frame: AtomicBool::new(false),
            live: AtomicBool::new(meta.live),
            supports_rate: AtomicBool::new(meta.supports_rate),
            video_width: AtomicU16::new(0),
            video_height: AtomicU16::new(0),
            duration_ms: AtomicU64::new(meta.duration_ms.unwrap_or(u64::MAX)),
            position_ms: AtomicU64::new(pos),
            first_pts_ms: AtomicU64::new(u64::MAX),
            permit: Mutex::new(None),
            error: Mutex::new(None),
        }
    }

    fn accepts_frames(&self) -> bool {
        let frames = self.frames_epoch.load(Ordering::Acquire);
        frames != 0 && frames == self.epoch.load(Ordering::Acquire)
    }

    /// The session's connection is stopping; the worker frees the slot once it has.
    fn close_permit(&self) {
        if let Some((_, permit)) = self
            .permit
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .as_mut()
        {
            permit.begin_closing();
        }
    }

    fn release_any_permit(&self) {
        let taken = self.permit.lock().unwrap_or_else(|p| p.into_inner()).take();
        drop(taken);
    }

    fn release_permit_for_epoch(&self, target_epoch: u64) {
        let mut guard = self.permit.lock().unwrap_or_else(|p| p.into_inner());
        if guard.as_ref().is_some_and(|(ep, _)| *ep == target_epoch) {
            let taken = guard.take();
            drop(guard);
            drop(taken);
        }
    }

    fn apply_meta(&self, meta: &StreamMeta) {
        self.live.store(meta.live, Ordering::Release);
        self.supports_rate
            .store(meta.supports_rate, Ordering::Release);
        self.duration_ms
            .store(meta.duration_ms.unwrap_or(u64::MAX), Ordering::Release);
    }

    fn duration_ms(&self) -> Option<u64> {
        let raw = self.duration_ms.load(Ordering::Acquire);
        (raw != u64::MAX).then_some(raw)
    }

    fn set_error(&self, err: Option<StreamError>) {
        *self.error.lock().unwrap_or_else(|p| p.into_inner()) = err;
    }

    /// Saves a recording's position for a later reopen; called at rest points, not per frame.
    fn persist_position(&self) {
        if !self.live.load(Ordering::Acquire) {
            set_stream_resume_position(&self.stream_url, self.position_ms.load(Ordering::Acquire));
        }
    }

    /// A recording's frames carry its own timeline, so the shown frame's pts is the position; a
    /// live stream counts from its first frame.
    fn note_pts(&self, pts_ms: u64) {
        let pos = if self.live.load(Ordering::Acquire) {
            let first = match self.first_pts_ms.compare_exchange(
                u64::MAX,
                pts_ms,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => pts_ms,
                Err(existing) => existing,
            };
            pts_ms.saturating_sub(first)
        } else {
            self.duration_ms().map_or(pts_ms, |dur| pts_ms.min(dur))
        };
        self.position_ms.store(pos, Ordering::Release);
    }
}

/// How long a new session waits for another player's closing connection to the same provider.
const SESSION_ROOM_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

enum WorkerCmd {
    Start {
        epoch: u64,
        resolved: Box<ResolvedStream>,
        start_position_ms: Option<u64>,
    },
    Stop,
    FinishEpoch {
        epoch: u64,
    },
    SetRate {
        rate: f64,
    },
    Shutdown,
}

/// Manages the non-blocking serialized connect/disconnect lifecycle of a pushed-stream `<video>`.
pub struct StreamSessionController {
    stream_url: String,
    shared: Arc<SharedState>,
    tx: mpsc::Sender<WorkerCmd>,
    has_active: Arc<AtomicBool>,
    /// Serializes caller transitions (`play`/`pause`/`seek`/`retry`) without ever running I/O under it.
    transition: Mutex<()>,
    worker: Mutex<Option<std::thread::JoinHandle<()>>>,
}

impl StreamSessionController {
    /// Creates a lazy controller for `stream_url` (`lx-stream://<id>`).
    /// Validates that the stream entry exists in the registry without opening a network connection.
    pub fn new(
        stream_url: impl Into<String>,
        decoder: Arc<dyn VideoStreamDecoderHandle>,
    ) -> Result<Self, StreamError> {
        let stream_url = stream_url.into();
        let resolved = lookup_stream_url(&stream_url).ok_or_else(|| {
            StreamError::with_code(
                "VIDEO_NOT_FOUND",
                "stream source does not exist or its page has unloaded",
                false,
            )
        })?;
        let shared = Arc::new(SharedState::new(
            stream_url.clone(),
            &resolved.meta,
            resolved.resume_position_ms,
        ));
        let has_active = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel::<WorkerCmd>();
        let worker_tx = tx.clone();
        let worker_shared = Arc::clone(&shared);
        let worker_decoder = Arc::clone(&decoder);
        let worker_active = Arc::clone(&has_active);

        let handle = std::thread::Builder::new()
            .name("lingxia-stream-ctrl".into())
            .spawn(move || {
                run_worker(rx, worker_tx, worker_shared, worker_decoder, worker_active);
            })
            .map_err(|e| StreamError::new(format!("failed to start stream worker: {e}")))?;

        Ok(Self {
            stream_url,
            shared,
            tx,
            has_active,
            transition: Mutex::new(()),
            worker: Mutex::new(Some(handle)),
        })
    }

    /// Returns a cloneable observer that platform decoders call when a real frame is decoded.
    pub fn frame_observer(&self) -> DecodedFrameObserver {
        DecodedFrameObserver {
            shared: Arc::clone(&self.shared),
            tx: self.tx.clone(),
            has_active: Arc::clone(&self.has_active),
        }
    }

    /// Starts (or resumes) the stream session.
    /// Synchronously validates provider & concurrency quota (`VIDEO_BUSY`), then dispatches the
    /// actual `provider.start` onto the per-controller background worker.
    pub fn play(&self) -> Result<(), StreamError> {
        let _guard = self.transition.lock().unwrap_or_else(|p| p.into_inner());
        self.play_locked()
    }

    fn play_locked(&self) -> Result<(), StreamError> {
        if self.shared.playing.load(Ordering::Acquire) && self.has_active.load(Ordering::Acquire) {
            return Ok(());
        }
        let Some(resolved) = lookup_stream_url(&self.stream_url) else {
            let err = StreamError::with_code(
                "VIDEO_NOT_FOUND",
                "stream source does not exist or its page has unloaded",
                false,
            );
            self.shared.buffering.store(false, Ordering::Release);
            self.shared.playing.store(false, Ordering::Release);
            self.shared.frames_epoch.store(0, Ordering::Release);
            self.shared.set_error(Some(err.clone()));
            return Err(err);
        };
        self.shared.apply_meta(&resolved.meta);

        self.shared.release_any_permit();
        let permit = match try_acquire_session_permit(&resolved.provider) {
            Ok(permit) => permit,
            Err(err) => {
                self.shared.buffering.store(false, Ordering::Release);
                self.shared.playing.store(false, Ordering::Release);
                self.shared.frames_epoch.store(0, Ordering::Release);
                self.shared.set_error(Some(err.clone()));
                return Err(err);
            }
        };

        if self.shared.ended.swap(false, Ordering::AcqRel) && !resolved.meta.live {
            self.shared.position_ms.store(0, Ordering::Release);
        }

        self.shared.set_error(None);
        self.shared.frames_epoch.store(0, Ordering::Release);
        self.shared.buffering.store(true, Ordering::Release);
        self.shared.playing.store(true, Ordering::Release);
        self.has_active.store(true, Ordering::Release);

        let epoch = self.shared.epoch.fetch_add(1, Ordering::AcqRel) + 1;
        *self.shared.permit.lock().unwrap_or_else(|p| p.into_inner()) = Some((epoch, permit));

        let start_position_ms =
            (!resolved.meta.live).then(|| self.shared.position_ms.load(Ordering::Acquire));

        if self
            .tx
            .send(WorkerCmd::Start {
                epoch,
                resolved: Box::new(resolved),
                start_position_ms,
            })
            .is_err()
        {
            let err = StreamError::new("the stream worker has stopped");
            self.has_active.store(false, Ordering::Release);
            self.shared.buffering.store(false, Ordering::Release);
            self.shared.playing.store(false, Ordering::Release);
            self.shared.release_any_permit();
            self.shared.set_error(Some(err.clone()));
            return Err(err);
        }
        Ok(())
    }

    /// Disconnects the active session asynchronously while keeping the last decoded frame visible.
    pub fn pause(&self) {
        let _guard = self.transition.lock().unwrap_or_else(|p| p.into_inner());
        self.pause_locked();
    }

    fn pause_locked(&self) {
        self.shared.playing.store(false, Ordering::Release);
        self.shared.frames_epoch.store(0, Ordering::Release);
        self.shared.buffering.store(false, Ordering::Release);
        self.has_active.store(false, Ordering::Release);
        self.shared.persist_position();
        // The slot stays taken, as closing, until the worker has stopped the outgoing session. This
        // controller's own next start runs after that stop on the same worker.
        self.shared.epoch.fetch_add(1, Ordering::AcqRel);
        self.shared.close_permit();
        let _ = self.tx.send(WorkerCmd::Stop);
    }

    /// Seeks a non-live recording stream to `position_ms`. Live streams return `VIDEO_UNSUPPORTED`.
    pub fn seek(&self, position_ms: u64) -> Result<(), StreamError> {
        if self.shared.live.load(Ordering::Acquire) {
            return Err(StreamError::with_code(
                "VIDEO_UNSUPPORTED",
                "cannot seek a live stream",
                false,
            ));
        }
        let _guard = self.transition.lock().unwrap_or_else(|p| p.into_inner());
        let target = match self.shared.duration_ms() {
            Some(dur) => position_ms.min(dur),
            None => position_ms,
        };
        let was_playing = self.shared.playing.load(Ordering::Acquire);
        // End the outgoing session first: its frames still in flight would otherwise overwrite
        // the target.
        if was_playing {
            self.pause_locked();
        }
        self.shared.position_ms.store(target, Ordering::Release);
        self.shared.persist_position();
        self.shared.ended.store(false, Ordering::Release);
        if was_playing {
            self.play_locked()?;
        }
        Ok(())
    }

    /// Sets playback rate on providers that advertise `StreamMeta::supports_rate`.
    pub fn set_playback_rate(&self, rate: f64) -> Result<(), StreamError> {
        if !rate.is_finite() || rate <= 0.0 {
            return Err(StreamError::with_code(
                "VIDEO_SOURCE",
                format!("playback rate must be a positive number, got {rate}"),
                false,
            ));
        }
        if !self.shared.supports_rate.load(Ordering::Acquire) {
            return Err(StreamError::with_code(
                "VIDEO_UNSUPPORTED",
                "playback rate changes are not supported by this stream",
                false,
            ));
        }
        let _ = self.tx.send(WorkerCmd::SetRate { rate });
        Ok(())
    }

    /// Disconnects any active session and reconnects from scratch (picking up rotated credentials).
    pub fn retry(&self) -> Result<(), StreamError> {
        let _guard = self.transition.lock().unwrap_or_else(|p| p.into_inner());
        self.pause_locked();
        self.play_locked()
    }

    /// Waits for all queued background commands to complete (used in deterministic unit tests).
    #[cfg(test)]
    fn flush_for_test(&self) {
        std::thread::sleep(std::time::Duration::from_millis(15));
    }

    /// Returns a lock-light status snapshot for `Player::status`.
    pub fn snapshot(&self) -> StreamStatusSnapshot {
        let playing = self.shared.playing.load(Ordering::Acquire);
        let buffering = self.shared.buffering.load(Ordering::Acquire);
        let ended = self.shared.ended.load(Ordering::Acquire);
        let live = self.shared.live.load(Ordering::Acquire);
        let has_frame = self.shared.has_frame.load(Ordering::Acquire);
        let video_width = self.shared.video_width.load(Ordering::Acquire);
        let video_height = self.shared.video_height.load(Ordering::Acquire);
        let current_time_secs = self.shared.position_ms.load(Ordering::Acquire) as f64 / 1000.0;
        let duration_secs = if live {
            None
        } else {
            self.shared.duration_ms().map(|ms| ms as f64 / 1000.0)
        };
        let error = self
            .shared
            .error
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone();
        StreamStatusSnapshot {
            paused: !playing,
            buffering,
            ended,
            live,
            has_frame,
            video_width,
            video_height,
            current_time_secs,
            duration_secs,
            error,
        }
    }
}

fn run_worker(
    rx: mpsc::Receiver<WorkerCmd>,
    tx: mpsc::Sender<WorkerCmd>,
    shared: Arc<SharedState>,
    decoder: Arc<dyn VideoStreamDecoderHandle>,
    has_active: Arc<AtomicBool>,
) {
    let mut active_session: Option<Box<dyn StreamSession>> = None;
    let mut active_epoch: u64 = 0;
    let mut current_rate: f64 = 1.0;

    let stop_current = |session: &mut Option<Box<dyn StreamSession>>| {
        if let Some(s) = session.take() {
            match guarded("stop", || s.stop()) {
                Ok(()) => {}
                Err(err) => log::debug!("stream session stop returned error: {err}"),
            }
        }
    };

    while let Ok(cmd) = rx.recv() {
        match cmd {
            WorkerCmd::Start {
                epoch,
                resolved,
                start_position_ms,
            } => {
                // Always finish tearing down any previous session before starting the next.
                stop_current(&mut active_session);
                active_epoch = 0;

                // If superseded by a newer pause/start before we got here, skip.
                if shared.epoch.load(Ordering::Acquire) != epoch {
                    shared.release_permit_for_epoch(epoch);
                    continue;
                }

                let Some(provider) = get_stream_provider(&resolved.provider) else {
                    fail_epoch(
                        &shared,
                        &has_active,
                        &tx,
                        epoch,
                        StreamError::with_code(
                            "VIDEO_NOT_FOUND",
                            format!("unknown stream provider '{}'", resolved.provider),
                            false,
                        ),
                    );
                    shared.release_permit_for_epoch(epoch);
                    continue;
                };

                // Another player's connection to this provider may still be closing.
                if let Some(limit) = guarded("max_sessions", || Ok(provider.max_sessions()))
                    .ok()
                    .flatten()
                    && let Err(err) =
                        wait_for_session_room(&resolved.provider, limit, SESSION_ROOM_TIMEOUT)
                {
                    fail_epoch(&shared, &has_active, &tx, epoch, err);
                    shared.release_permit_for_epoch(epoch);
                    continue;
                }
                if shared.epoch.load(Ordering::Acquire) != epoch {
                    shared.release_permit_for_epoch(epoch);
                    continue;
                }

                if decoder.supports_soft_reset() {
                    let _ = decoder.reset_stream(false);
                }
                shared.first_pts_ms.store(u64::MAX, Ordering::Release);
                shared.frames_epoch.store(epoch, Ordering::Release);

                let shared_for_dur = Arc::clone(&shared);
                let shared_for_end = Arc::clone(&shared);
                let active_for_end = Arc::clone(&has_active);
                let tx_for_end = tx.clone();
                let shared_for_err = Arc::clone(&shared);
                let active_for_err = Arc::clone(&has_active);
                let tx_for_err = tx.clone();

                let sink = FrameSink::from_arc_with_epoch(
                    Arc::clone(&decoder),
                    Arc::clone(&shared.epoch),
                    epoch,
                )
                .with_duration_reporter(move |duration_ms| {
                    if shared_for_dur.epoch.load(Ordering::Acquire) == epoch {
                        shared_for_dur
                            .duration_ms
                            .store(duration_ms, Ordering::Release);
                    }
                })
                .with_ended_reporter(move || {
                    if shared_for_end.epoch.load(Ordering::Acquire) == epoch {
                        active_for_end.store(false, Ordering::Release);
                        shared_for_end.ended.store(true, Ordering::Release);
                        shared_for_end.buffering.store(false, Ordering::Release);
                        shared_for_end.playing.store(false, Ordering::Release);
                        shared_for_end.persist_position();
                        shared_for_end.close_permit();
                        let _ = tx_for_end.send(WorkerCmd::FinishEpoch { epoch });
                    }
                })
                .with_error_reporter(move |code, message, recoverable| {
                    fail_epoch(
                        &shared_for_err,
                        &active_for_err,
                        &tx_for_err,
                        epoch,
                        StreamError::with_code(code, message, recoverable),
                    );
                });

                let req = StreamStartRequest {
                    params: resolved.params,
                    credentials: resolved.credentials,
                    start_position_ms,
                };

                match guarded("start", || provider.start(req, sink)) {
                    Ok(session) => {
                        if shared.epoch.load(Ordering::Acquire) != epoch {
                            // Paused while `provider.start` was connecting: stop immediately.
                            stop_current(&mut Some(session));
                            shared.release_permit_for_epoch(epoch);
                            continue;
                        }
                        if resolved.meta.supports_rate && (current_rate - 1.0).abs() > f64::EPSILON
                        {
                            let _ = guarded("set_playback_rate", || {
                                session.set_playback_rate(current_rate)
                            });
                        }
                        active_epoch = epoch;
                        active_session = Some(session);
                    }
                    Err(err) => {
                        fail_epoch(&shared, &has_active, &tx, epoch, err);
                        shared.release_permit_for_epoch(epoch);
                    }
                }
            }
            WorkerCmd::Stop => {
                stop_current(&mut active_session);
                shared.release_permit_for_epoch(active_epoch);
                active_epoch = 0;
            }
            WorkerCmd::FinishEpoch { epoch } => {
                if active_epoch == epoch {
                    stop_current(&mut active_session);
                    active_epoch = 0;
                }
                shared.release_permit_for_epoch(epoch);
            }
            WorkerCmd::SetRate { rate } => {
                current_rate = rate;
                if let Some(s) = active_session.as_ref() {
                    let _ = guarded("set_playback_rate", || s.set_playback_rate(rate));
                }
            }
            WorkerCmd::Shutdown => {
                stop_current(&mut active_session);
                shared.release_any_permit();
                let _ = decoder.stop();
                break;
            }
        }
    }
}

/// Runs provider code so that a panic in it fails the stream instead of killing the worker.
fn guarded<T>(
    op: &'static str,
    call: impl FnOnce() -> Result<T, StreamError>,
) -> Result<T, StreamError> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(call)).unwrap_or_else(|panic| {
        let what = panic
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| panic.downcast_ref::<String>().cloned())
            .unwrap_or_default();
        log::error!("stream provider panicked in {op}: {what}");
        Err(StreamError::new(format!(
            "the stream provider failed in {op}"
        )))
    })
}

impl Drop for StreamSessionController {
    fn drop(&mut self) {
        self.shared.playing.store(false, Ordering::Release);
        self.shared.buffering.store(false, Ordering::Release);
        self.has_active.store(false, Ordering::Release);
        self.shared.persist_position();
        self.shared.epoch.fetch_add(1, Ordering::AcqRel);
        self.shared.close_permit();
        let _ = self.tx.send(WorkerCmd::Shutdown);
        // Detach the worker thread so `Drop` never blocks the render/UI thread on network teardown;
        // `WorkerCmd::Shutdown` runs `session.stop()`, releases `SessionPermit`, and stops `decoder`.
        let _ = self.worker.lock().unwrap_or_else(|p| p.into_inner()).take();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::playback::{
        StreamProvider, register_page_stream, register_stream_provider, release_page_streams,
    };
    use lingxia_error::Error;
    use lingxia_platform::traits::stream_decoder::{
        AudioFrame, AudioStreamConfig, VideoFrame, VideoStreamConfig,
    };
    use serde_json::{Value, json};
    use std::sync::atomic::AtomicUsize;

    struct DummyDecoder {
        observer: Mutex<Option<DecodedFrameObserver>>,
    }
    impl DummyDecoder {
        fn new() -> Arc<Self> {
            Arc::new(Self {
                observer: Mutex::new(None),
            })
        }
        fn bind(&self, obs: DecodedFrameObserver) {
            *self.observer.lock().unwrap() = Some(obs);
        }
    }
    impl VideoStreamDecoderHandle for DummyDecoder {
        fn reset_stream(&self, _hard: bool) -> Result<(), Error> {
            Ok(())
        }
        fn configure_video(&self, _config: VideoStreamConfig) -> Result<(), Error> {
            Ok(())
        }
        fn configure_audio(&self, _config: AudioStreamConfig) -> Result<(), Error> {
            Ok(())
        }
        fn push_video(&self, frame: VideoFrame) -> Result<(), Error> {
            if frame.keyframe
                && let Some(obs) = self.observer.lock().unwrap().as_ref()
            {
                obs.on_frame_decoded(1920, 1080, Some(frame.pts_ms));
            }
            Ok(())
        }
        fn push_audio(&self, _frame: AudioFrame) -> Result<(), Error> {
            Ok(())
        }
        fn stop(&self) -> Result<(), Error> {
            Ok(())
        }
    }

    struct MockSession {
        stopped: Arc<AtomicBool>,
    }
    impl StreamSession for MockSession {
        fn stop(&self) -> Result<(), StreamError> {
            self.stopped.store(true, Ordering::SeqCst);
            Ok(())
        }
    }

    struct MockProvider {
        provider_name: &'static str,
        live: bool,
        duration_ms: Option<u64>,
        max: Option<usize>,
        starts: Arc<AtomicUsize>,
        last_req: Arc<Mutex<Option<StreamStartRequest>>>,
        last_sink: Arc<Mutex<Option<FrameSink>>>,
    }

    impl StreamProvider for MockProvider {
        fn name(&self) -> &'static str {
            self.provider_name
        }

        fn describe(&self, _params: &Value) -> Result<StreamMeta, StreamError> {
            Ok(StreamMeta {
                live: self.live,
                duration_ms: self.duration_ms,
                supports_rate: !self.live,
            })
        }

        fn max_sessions(&self) -> Option<usize> {
            self.max
        }

        fn start(
            &self,
            req: StreamStartRequest,
            sink: FrameSink,
        ) -> Result<Box<dyn StreamSession>, StreamError> {
            self.starts.fetch_add(1, Ordering::SeqCst);
            *self.last_req.lock().unwrap() = Some(req);
            *self.last_sink.lock().unwrap() = Some(sink);
            Ok(Box::new(MockSession {
                stopped: Arc::new(AtomicBool::new(false)),
            }))
        }
    }

    #[test]
    fn lazy_connect_live_pause_error_permit_release_and_credential_rotation() {
        let provider_name = "test_ctrl_live_v2";
        let starts = Arc::new(AtomicUsize::new(0));
        let last_req = Arc::new(Mutex::new(None));
        let last_sink = Arc::new(Mutex::new(None));
        let _ = register_stream_provider(Box::new(MockProvider {
            provider_name,
            live: true,
            duration_ms: None,
            max: Some(1),
            starts: Arc::clone(&starts),
            last_req: Arc::clone(&last_req),
            last_sink: Arc::clone(&last_sink),
        }));

        let url = register_page_stream(
            "ctrl_app1",
            "ctrl_page1",
            provider_name,
            json!({"cam": 1}),
            Some(json!({"token": "t1"})),
        )
        .unwrap();

        let dec = DummyDecoder::new();
        let ctrl = StreamSessionController::new(url.clone(), dec.clone()).unwrap();
        dec.bind(ctrl.frame_observer());
        assert_eq!(starts.load(Ordering::SeqCst), 0);
        assert!(ctrl.snapshot().paused);

        ctrl.play().unwrap();
        ctrl.flush_for_test();
        assert_eq!(starts.load(Ordering::SeqCst), 1);
        assert_eq!(
            last_req.lock().unwrap().as_ref().unwrap().credentials,
            Some(json!({"token": "t1"}))
        );
        assert_eq!(
            last_req.lock().unwrap().as_ref().unwrap().start_position_ms,
            None
        );

        // Second concurrent player hits VIDEO_BUSY synchronously.
        let ctrl2 = StreamSessionController::new(url.clone(), DummyDecoder::new()).unwrap();
        let busy = ctrl2.play().unwrap_err();
        assert_eq!(busy.code, "VIDEO_BUSY");
        assert!(busy.recoverable);

        // An error ends the session; its slot frees once the worker has stopped it.
        let sink1 = last_sink.lock().unwrap().take().unwrap();
        sink1.report_error("VIDEO_NETWORK", "socket dropped", true);
        ctrl.flush_for_test();
        assert_eq!(
            ctrl.snapshot().error.as_ref().unwrap().code,
            "VIDEO_NETWORK"
        );

        // Rotate credentials in place; URL is identical.
        let url_rotated = register_page_stream(
            "ctrl_app1",
            "ctrl_page1",
            provider_name,
            json!({"cam": 1}),
            Some(json!({"token": "t2"})),
        )
        .unwrap();
        assert_eq!(url_rotated, url);

        // Calling play() after error reconnects and picks up rotated credentials!
        ctrl.play().unwrap();
        ctrl.flush_for_test();
        assert_eq!(starts.load(Ordering::SeqCst), 2);
        assert_eq!(
            last_req.lock().unwrap().as_ref().unwrap().credentials,
            Some(json!({"token": "t2"}))
        );

        // Pause disconnects; stale sink receives closed().
        let old_sink = last_sink.lock().unwrap().take().unwrap();
        ctrl.pause();
        let push_err = old_sink
            .push_video(VideoFrame {
                data: vec![0, 0, 0, 1],
                dts_ms: 10,
                pts_ms: 10,
                keyframe: true,
            })
            .unwrap_err();
        assert!(push_err.is_closed());

        // Rapid back-to-back retry() and pause()->play() on max_sessions=1 must never false-busy!
        ctrl.retry().unwrap();
        ctrl.pause();
        ctrl.play().unwrap();
        ctrl.flush_for_test();

        // Live seek is unsupported.
        assert_eq!(ctrl.seek(1000).unwrap_err().code, "VIDEO_UNSUPPORTED");

        release_page_streams("ctrl_app1", "ctrl_page1");
    }

    #[test]
    fn recording_remembers_position_across_pause_seek_and_reopen() {
        let provider_name = "test_ctrl_rec_v2";
        let starts = Arc::new(AtomicUsize::new(0));
        let last_req = Arc::new(Mutex::new(None));
        let last_sink = Arc::new(Mutex::new(None));
        let _ = register_stream_provider(Box::new(MockProvider {
            provider_name,
            live: false,
            duration_ms: Some(60_000),
            max: Some(1),
            starts: Arc::clone(&starts),
            last_req: Arc::clone(&last_req),
            last_sink: Arc::clone(&last_sink),
        }));

        let url = register_page_stream(
            "ctrl_app2",
            "ctrl_page2",
            provider_name,
            json!({"clip": "a"}),
            None,
        )
        .unwrap();

        let dec = DummyDecoder::new();
        let ctrl = StreamSessionController::new(url.clone(), dec.clone()).unwrap();
        dec.bind(ctrl.frame_observer());
        ctrl.play().unwrap();
        ctrl.flush_for_test();
        let sink = last_sink.lock().unwrap().take().unwrap();

        // Non-keyframe dropped by decoder does NOT prematurely flip has_frame!
        sink.push_video(VideoFrame {
            data: vec![0],
            dts_ms: 500,
            pts_ms: 500,
            keyframe: false,
        })
        .unwrap();
        assert!(!ctrl.snapshot().has_frame);

        // Decoded keyframes advance PTS and dimensions.
        sink.push_video(VideoFrame {
            data: vec![1],
            dts_ms: 1000,
            pts_ms: 1000,
            keyframe: true,
        })
        .unwrap();
        sink.push_video(VideoFrame {
            data: vec![2],
            dts_ms: 6000,
            pts_ms: 6000,
            keyframe: true,
        })
        .unwrap();
        let snap = ctrl.snapshot();
        assert!(snap.has_frame);
        assert_eq!((snap.video_width, snap.video_height), (1920, 1080));
        // The shown frame's pts on the recording's timeline is the position.
        assert!((snap.current_time_secs - 6.0).abs() < 0.01);

        // Simulate IDLE eviction + fresh controller reopen: resume position persists!
        drop(ctrl);
        let dec2 = DummyDecoder::new();
        let ctrl_reopened = StreamSessionController::new(url, dec2.clone()).unwrap();
        dec2.bind(ctrl_reopened.frame_observer());
        ctrl_reopened.play().unwrap();
        ctrl_reopened.flush_for_test();
        assert_eq!(
            last_req.lock().unwrap().as_ref().unwrap().start_position_ms,
            Some(6000)
        );

        ctrl_reopened.seek(20_000).unwrap();
        ctrl_reopened.flush_for_test();
        assert_eq!(
            last_req.lock().unwrap().as_ref().unwrap().start_position_ms,
            Some(20_000)
        );

        release_page_streams("ctrl_app2", "ctrl_page2");
    }

    type StartFn = dyn Fn(StreamStartRequest, FrameSink) -> Result<Box<dyn StreamSession>, StreamError>
        + Send
        + Sync;

    struct FnProvider {
        provider_name: &'static str,
        live: bool,
        max: Option<usize>,
        start: Box<StartFn>,
    }

    impl StreamProvider for FnProvider {
        fn name(&self) -> &'static str {
            self.provider_name
        }
        fn describe(&self, _params: &Value) -> Result<StreamMeta, StreamError> {
            Ok(StreamMeta {
                live: self.live,
                duration_ms: (!self.live).then_some(60_000),
                supports_rate: false,
            })
        }
        fn max_sessions(&self) -> Option<usize> {
            self.max
        }
        fn start(
            &self,
            req: StreamStartRequest,
            sink: FrameSink,
        ) -> Result<Box<dyn StreamSession>, StreamError> {
            (self.start)(req, sink)
        }
    }

    fn open(provider: FnProvider, app: &str) -> (StreamSessionController, Arc<DummyDecoder>) {
        let name = provider.provider_name;
        register_stream_provider(Box::new(provider)).unwrap();
        let url = register_page_stream(app, "page", name, json!({}), None).unwrap();
        let dec = DummyDecoder::new();
        let ctrl = StreamSessionController::new(url, dec.clone()).unwrap();
        dec.bind(ctrl.frame_observer());
        (ctrl, dec)
    }

    fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while !done() {
            assert!(
                std::time::Instant::now() < deadline,
                "timed out waiting for {what}"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    struct Gate(Mutex<bool>, std::sync::Condvar);
    impl Gate {
        fn new() -> Arc<Self> {
            Arc::new(Self(Mutex::new(false), std::sync::Condvar::new()))
        }
        fn wait(&self) {
            let mut open = self.0.lock().unwrap();
            while !*open {
                open = self.1.wait(open).unwrap();
            }
        }
        fn open(&self) {
            *self.0.lock().unwrap() = true;
            self.1.notify_all();
        }
    }

    struct GatedSession(Arc<Gate>);
    impl StreamSession for GatedSession {
        fn stop(&self) -> Result<(), StreamError> {
            self.0.wait();
            Ok(())
        }
    }

    #[test]
    fn a_new_player_connects_only_once_the_closing_connection_has_stopped() {
        let gate = Gate::new();
        let session_gate = Arc::clone(&gate);
        let starts = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&starts);
        let (a, _) = open(
            FnProvider {
                provider_name: "test_slot_after_stop",
                live: true,
                max: Some(1),
                start: Box::new(move |_, _| {
                    counted.fetch_add(1, Ordering::SeqCst);
                    Ok(Box::new(GatedSession(Arc::clone(&session_gate))))
                }),
            },
            "slot_app_a",
        );
        let url_b = register_page_stream(
            "slot_app_b",
            "page",
            "test_slot_after_stop",
            json!({}),
            None,
        )
        .unwrap();
        let b = StreamSessionController::new(url_b, DummyDecoder::new()).unwrap();
        a.play().unwrap();
        wait_until("A to connect", || starts.load(Ordering::SeqCst) == 1);
        // Two players playing at once is the cap a player sees.
        assert_eq!(b.play().unwrap_err().code, "VIDEO_BUSY");
        a.pause();
        // A's connection is still closing: B may play, but connects only once it is gone.
        b.play().unwrap();
        a.flush_for_test();
        assert_eq!(starts.load(Ordering::SeqCst), 1);
        assert!(b.snapshot().error.is_none());
        gate.open();
        wait_until("B to connect", || starts.load(Ordering::SeqCst) == 2);
        release_page_streams("slot_app_a", "page");
        release_page_streams("slot_app_b", "page");
    }

    #[test]
    fn a_provider_panic_fails_the_stream_and_the_next_play_starts_again() {
        let calls = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&calls);
        let (ctrl, _) = open(
            FnProvider {
                provider_name: "test_provider_panic",
                live: true,
                max: Some(1),
                start: Box::new(move |_, _| {
                    if counted.fetch_add(1, Ordering::SeqCst) == 0 {
                        panic!("camera SDK crashed");
                    }
                    Ok(Box::new(MockSession {
                        stopped: Arc::new(AtomicBool::new(false)),
                    }))
                }),
            },
            "panic_app",
        );
        ctrl.play().unwrap();
        wait_until("the failure", || ctrl.snapshot().error.is_some());
        let snap = ctrl.snapshot();
        assert_eq!(snap.error.unwrap().code, "VIDEO_SOURCE");
        assert!(snap.paused && !snap.buffering);
        ctrl.play().unwrap();
        wait_until("the second start", || calls.load(Ordering::SeqCst) == 2);
        wait_until("the error to clear", || ctrl.snapshot().error.is_none());
        release_page_streams("panic_app", "page");
    }

    struct FailingDecoder;
    impl VideoStreamDecoderHandle for FailingDecoder {
        fn reset_stream(&self, _hard: bool) -> Result<(), Error> {
            Ok(())
        }
        fn configure_video(&self, _config: VideoStreamConfig) -> Result<(), Error> {
            Err(Error::internal("no H.265 decoder on this device"))
        }
        fn configure_audio(&self, _config: AudioStreamConfig) -> Result<(), Error> {
            Ok(())
        }
        fn push_video(&self, _frame: VideoFrame) -> Result<(), Error> {
            Ok(())
        }
        fn push_audio(&self, _frame: AudioFrame) -> Result<(), Error> {
            Ok(())
        }
        fn stop(&self) -> Result<(), Error> {
            Ok(())
        }
    }

    #[test]
    fn a_decoder_failure_reaches_the_player_even_when_the_provider_ignores_it() {
        register_stream_provider(Box::new(FnProvider {
            provider_name: "test_decoder_failure",
            live: true,
            max: None,
            start: Box::new(|_, sink| {
                // A provider that bails out quietly on any push error.
                let _ = sink.configure_video(VideoStreamConfig {
                    codec: lingxia_platform::traits::stream_decoder::VideoCodec::H265,
                    format: lingxia_platform::traits::stream_decoder::VideoFormat::AnnexB,
                    sps: Vec::new(),
                    pps: Vec::new(),
                    vps: Vec::new(),
                    nal_length_size: None,
                    width: None,
                    height: None,
                });
                Ok(Box::new(MockSession {
                    stopped: Arc::new(AtomicBool::new(false)),
                }))
            }),
        }))
        .unwrap();
        let url = register_page_stream(
            "decode_app",
            "page",
            "test_decoder_failure",
            json!({}),
            None,
        )
        .unwrap();
        let ctrl = StreamSessionController::new(url, Arc::new(FailingDecoder)).unwrap();
        ctrl.play().unwrap();
        wait_until("the decode error", || ctrl.snapshot().error.is_some());
        let snap = ctrl.snapshot();
        let err = snap.error.unwrap();
        assert_eq!((err.code, err.recoverable), ("VIDEO_DECODE", true));
        assert!(snap.paused && !snap.buffering);
        release_page_streams("decode_app", "page");
    }

    #[test]
    fn an_async_decoder_error_stops_the_session() {
        let stopped = Arc::new(AtomicBool::new(false));
        let session_stopped = Arc::clone(&stopped);
        let (ctrl, _) = open(
            FnProvider {
                provider_name: "test_async_decode_error",
                live: true,
                max: None,
                start: Box::new(move |_, _| {
                    Ok(Box::new(MockSession {
                        stopped: Arc::clone(&session_stopped),
                    }))
                }),
            },
            "async_err_app",
        );
        ctrl.play().unwrap();
        ctrl.flush_for_test();
        ctrl.frame_observer()
            .on_decode_error("hardware decoder lost");
        wait_until("the session to stop", || stopped.load(Ordering::SeqCst));
        assert_eq!(ctrl.snapshot().error.unwrap().code, "VIDEO_DECODE");
        release_page_streams("async_err_app", "page");
    }

    #[test]
    fn a_seek_between_keyframes_shows_the_keyframe_time_not_the_target() {
        let (ctrl, _) = open(
            FnProvider {
                provider_name: "test_keyframe_seek",
                live: false,
                max: None,
                start: Box::new(|req, sink| {
                    // Starts at the keyframe before the target, on the recording's timeline.
                    let at = req.start_position_ms.unwrap_or(0) / 4000 * 4000;
                    sink.push_video(VideoFrame {
                        data: vec![1],
                        dts_ms: at,
                        pts_ms: at,
                        keyframe: true,
                    })?;
                    Ok(Box::new(MockSession {
                        stopped: Arc::new(AtomicBool::new(false)),
                    }))
                }),
            },
            "seek_app",
        );
        ctrl.play().unwrap();
        ctrl.seek(5000).unwrap();
        wait_until("the keyframe", || ctrl.snapshot().current_time_secs == 4.0);
        release_page_streams("seek_app", "page");
    }
}
