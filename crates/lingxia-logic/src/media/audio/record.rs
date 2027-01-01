//! One microphone per process, one capture thread per recording. The thread writes the WAV file;
//! only the byte count, the meter and the outcome cross into Logic, which reads samples back from
//! the file, so a slow or late reader loses nothing.
use super::{AudioContextService, OwnedAudio, track};
use lingxia_error::Error;
use lingxia_media::audio::AudioError;
use lingxia_platform::traits::audio::{AudioBackend, AudioCommand, RecordStatus, emit_audio_event};
use lingxia_platform::traits::audio::{attach_pcm, detach_pcm};
use lingxia_service::storage::{StorageShort, is_storage_full};
use lxapp::LxApp;
use rong::function::Optional;
use rong::{HostError, JSArrayBuffer, JSContext, JSFunc, JSObject, JSResult, RongJSError, Source};
use std::{
    collections::VecDeque,
    fs::{File, remove_file},
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc, Condvar, Mutex, MutexGuard,
        atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering},
        mpsc::{self, RecvTimeoutError},
    },
    time::{Duration, Instant},
};
use tokio::sync::Notify;

/// A turn's action while it is live; anything else is on its way out.
const LIVE: u8 = 0;
const STOP: u8 = 1;
const CANCEL: u8 = 2;
const HIDDEN: u8 = 3;
/// It ended by itself.
const ENDED: u8 = 4;

const HEADER: u64 = 44;
/// How much a recording may grow between two looks at the temp quota.
const QUOTA_STEP: u32 = 256 * 1024;
/// Kept on disk while recording, so a full device still has room to finish the file.
const RESERVE: usize = 16 * 1024;
/// Captured audio that may wait for a slow disk.
const QUEUE: Duration = Duration::from_secs(5);
const TICK: Duration = Duration::from_millis(50);
/// How often a waiting capture looks at what Logic asked.
const POLL: Duration = Duration::from_millis(25);
/// How long `stop()` waits for the packet the input is still filling.
const TAIL: Duration = Duration::from_millis(150);
/// An input that opened but sends nothing.
const OPEN_PATIENCE: Duration = Duration::from_secs(10);
const INPUT_PATIENCE: Duration = Duration::from_secs(3);

#[derive(Debug, Clone)]
enum Failure {
    Denied,
    Missing,
    Aborted,
    InUse,
    Hidden,
    Interrupted,
    Quota(AudioError),
    Full(StorageShort),
    Io(String),
}
impl Failure {
    fn error(self) -> RongJSError {
        match self {
            Self::Denied => crate::i18n::js_error_from_business_code(3003),
            Self::Missing => crate::i18n::js_error_from_business_code_with_detail(
                6001,
                "the device has no microphone",
            ),
            Self::Aborted => crate::task_object::abort_error(),
            Self::InUse => {
                crate::i18n::js_state_error("microphoneInUse", "another recording is live")
            }
            Self::Hidden => crate::i18n::js_state_error("appHidden", "the lxapp is hidden"),
            Self::Interrupted => crate::i18n::js_state_error(
                "audioInterrupted",
                "a call or another app holds the microphone",
            ),
            Self::Quota(error) => super::audio_js_error(&error),
            Self::Full(short) => crate::fs::storage::storage_full_to_js(short),
            Self::Io(detail) => {
                HostError::new(rong::error::E_IO, format!("recording failed: {detail}")).into()
            }
        }
    }
}
impl From<io::Error> for Failure {
    fn from(error: io::Error) -> Self {
        if is_storage_full(&error) {
            Self::Full(StorageShort::of(&error).unwrap_or_else(StorageShort::unknown))
        } else {
            Self::Io(error.to_string())
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum End {
    Stop,
    MaxDuration,
    AppHidden,
    Interrupted,
    InputLost,
    StorageFull,
}
impl End {
    fn as_str(self) -> &'static str {
        match self {
            Self::Stop => "stop",
            Self::MaxDuration => "maxDuration",
            Self::AppHidden => "appHidden",
            Self::Interrupted => "interrupted",
            Self::InputLost => "inputLost",
            Self::StorageFull => "storageFull",
        }
    }
}

/// What a recording asks of its lxapp and host.
trait Studio: Send + Sync + 'static {
    fn send(&self, command: &AudioCommand) -> Result<(), Error>;
    fn is_shown(&self) -> bool;
    fn output_path(&self) -> Result<PathBuf, Error>;
    /// Whether a file of `bytes` at `path` fits the session's temp limit.
    fn fit(&self, path: &Path, bytes: u64) -> Result<(), AudioError>;
    fn write(&self, file: &mut File, path: &Path, offset: u64, bytes: &[u8]) -> io::Result<()>;
    fn register(&self, path: &Path) -> Result<String, Error>;
}

impl Studio for LxApp {
    fn send(&self, command: &AudioCommand) -> Result<(), Error> {
        AudioBackend::send(&*self.platform, command)
    }
    fn is_shown(&self) -> bool {
        LxApp::is_shown(self)
    }
    fn output_path(&self) -> Result<PathBuf, Error> {
        self.temp_output_path("record", Some("wav"))
    }
    fn fit(&self, path: &Path, bytes: u64) -> Result<(), AudioError> {
        super::source::ensure_temp_quota(self, path, bytes)
    }
    fn write(&self, file: &mut File, path: &Path, offset: u64, bytes: &[u8]) -> io::Result<()> {
        crate::fs::storage::with_disk_pressure_recovery(path, bytes.len() as u64, &[], || {
            file.seek(SeekFrom::Start(offset))?;
            file.write_all(bytes)
        })
    }
    fn register(&self, path: &Path) -> Result<String, Error> {
        // Over the temp limit only if other files grew meanwhile; the clip is recorded already.
        self.register_temp_file(path)
            .or_else(|_| self.grant_transient_file_access(path))
            .map(|uri| uri.as_str().to_owned())
    }
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// One recording's hold on the microphone. A live one is refused to others; an ending one is
/// waited for.
#[derive(Default)]
struct Turn {
    action: AtomicU8,
    released: Mutex<bool>,
    freed: Condvar,
}

static LAST: Mutex<Option<Arc<Turn>>> = Mutex::new(None);

impl Turn {
    /// The next turn, and the ending one it follows.
    fn take() -> Result<(Arc<Self>, Option<Arc<Self>>), Failure> {
        let mut last = locked(&LAST);
        let previous = last.take().filter(|turn| !*locked(&turn.released));
        if previous.as_ref().is_some_and(|turn| turn.action() == LIVE) {
            *last = previous;
            return Err(Failure::InUse);
        }
        let turn = Arc::new(Self::default());
        *last = Some(turn.clone());
        Ok((turn, previous))
    }
    fn action(&self) -> u8 {
        self.action.load(Ordering::Acquire)
    }
    /// Ask it to end; the first to ask says how.
    fn end(&self, action: u8) {
        let _ = self
            .action
            .compare_exchange(LIVE, action, Ordering::AcqRel, Ordering::Acquire);
    }
    /// Discarding wins over every other ending.
    fn cancel(&self) {
        self.action.store(CANCEL, Ordering::Release);
    }
    fn release(&self) {
        *locked(&self.released) = true;
        self.freed.notify_all();
    }
    fn released_within(&self, wait: Duration) -> bool {
        let released = locked(&self.released);
        let (released, _) = self
            .freed
            .wait_timeout_while(released, wait, |released| !*released)
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *released
    }
}

/// Released however its thread ends, a panic included.
struct Lease<'a>(&'a Turn);
impl Drop for Lease<'_> {
    fn drop(&mut self) {
        self.0.end(ENDED);
        self.0.release();
    }
}

#[derive(Debug, Clone)]
struct Clip {
    uri: String,
    path: PathBuf,
    ended: End,
}

/// What Logic hears: merged until it listens, so no peak is lost.
#[derive(Default)]
struct Update {
    bytes: u32,
    /// Bytes metered, and their peak.
    meter: Option<(u32, u16)>,
    outcome: Option<Result<Clip, Failure>>,
    fresh: bool,
}

#[derive(Default)]
struct Feed {
    update: Mutex<Update>,
    /// The finished file until Logic has the clip.
    undelivered: Mutex<Option<PathBuf>>,
    reader: Mutex<Option<File>>,
    wake: Notify,
}

impl Feed {
    fn publish(&self, bytes: u32, meter: Option<(u32, u16)>) {
        let mut update = locked(&self.update);
        update.bytes = bytes;
        update.fresh = true;
        if let Some((at, peak)) = meter {
            let before = update.meter.map_or(0, |(_, peak)| peak);
            update.meter = Some((at, peak.max(before)));
        }
        drop(update);
        self.wake.notify_one();
    }
    fn finish(&self, turn: &Turn, bytes: u32, outcome: Result<Clip, Failure>) {
        let mut undelivered = locked(&self.undelivered);
        let outcome = match outcome {
            Ok(clip) if turn.action() == CANCEL => {
                let _ = remove_file(&clip.path);
                Err(Failure::Aborted)
            }
            Ok(clip) => {
                *undelivered = Some(clip.path.clone());
                Ok(clip)
            }
            Err(failure) => Err(failure),
        };
        drop(undelivered);
        let mut update = locked(&self.update);
        update.bytes = bytes;
        update.outcome = Some(outcome);
        drop(update);
        self.wake.notify_one();
    }
    /// Discard the recording, a finished clip Logic has not received included.
    fn cancel(&self, turn: &Turn) {
        let undelivered = {
            let mut undelivered = locked(&self.undelivered);
            turn.cancel();
            undelivered.take()
        };
        if let Some(path) = undelivered {
            let _ = remove_file(path);
        }
        locked(&self.reader).take();
    }
    async fn next(&self) -> Update {
        loop {
            {
                let mut update = locked(&self.update);
                if update.fresh || update.outcome.is_some() {
                    update.fresh = false;
                    return Update {
                        bytes: update.bytes,
                        meter: update.meter.take(),
                        outcome: update.outcome.take(),
                        fresh: false,
                    };
                }
            }
            self.wake.notified().await;
        }
    }
}

struct Input<'a> {
    studio: &'a dyn Studio,
    turn: &'a Turn,
    id: u64,
    /// False once something outside the app ended the recording: it may still hold the audio.
    resume: bool,
    notice: Arc<Mutex<Notice>>,
}

/// Whether the app's other audio has been told to make way.
#[derive(Default, PartialEq, Eq)]
enum Notice {
    #[default]
    Waiting,
    Given,
    Over,
}
impl Notice {
    /// As the input opens, not before: a refused permission leaves the players alone.
    fn give(notice: &Mutex<Self>) {
        let mut notice = locked(notice);
        if *notice == Self::Waiting {
            *notice = Self::Given;
            emit_audio_event(r#"{"event":"recording","active":true}"#.into());
        }
    }
}
impl Drop for Input<'_> {
    fn drop(&mut self) {
        let _ = self.studio.send(&AudioCommand::RecordStop { id: self.id });
        detach_pcm(self.id);
        lingxia_messaging::remove_callback(self.id);
        if std::mem::replace(&mut *locked(&self.notice), Notice::Over) == Notice::Given {
            emit_audio_event(format!(
                r#"{{"event":"recording","active":false,"shouldResume":{}}}"#,
                self.resume
            ));
        }
        self.turn.end(ENDED);
        self.turn.release();
    }
}

pub(super) struct Control(Arc<Turn>);
impl OwnedAudio for Control {
    fn shut_down(&self) {
        self.0.cancel()
    }
}
impl Drop for Control {
    fn drop(&mut self) {
        self.shut_down()
    }
}

/// Peaks over 50 ms of samples each, let out one per tick however the input packs them.
struct Meter {
    slice: usize,
    filled: usize,
    peak: u16,
    ready: VecDeque<(u32, u16)>,
    due: Instant,
}
impl Meter {
    /// Slices that may wait before they are merged: a large packet's worth.
    const BACKLOG: usize = 4;

    fn new(rate: u32, now: Instant) -> Self {
        Self {
            slice: rate as usize / 20,
            filled: 0,
            peak: 0,
            ready: VecDeque::new(),
            due: now,
        }
    }
    /// `start` is how many bytes came before `pcm`.
    fn push(&mut self, start: u32, pcm: &[u8]) {
        for (index, sample) in pcm.as_chunks::<2>().0.iter().enumerate() {
            let sample = i16::from_le_bytes(*sample).unsigned_abs();
            self.peak = self.peak.max(sample);
            self.filled += 1;
            if self.filled == self.slice {
                self.ready
                    .push_back((start + (index as u32 + 1) * 2, self.peak));
                self.filled = 0;
                self.peak = 0;
            }
        }
    }
    fn take(&mut self, now: Instant) -> Option<(u32, u16)> {
        if now < self.due {
            return None;
        }
        let (mut at, mut peak) = self.ready.pop_front()?;
        while self.ready.len() >= Self::BACKLOG {
            let next = self.ready.pop_front()?;
            at = next.0;
            peak = peak.max(next.1);
        }
        // Keep the cadence over a late tick, but never catch up in a burst.
        let next = self.due + TICK;
        self.due = if next > now { next } else { now + TICK };
        Some((at, peak))
    }
    fn wait(&self, now: Instant) -> Duration {
        if self.ready.is_empty() {
            POLL
        } else {
            self.due.saturating_duration_since(now).min(POLL)
        }
    }
}

/// Room taken on disk, given back to finish the file.
struct Reserve(PathBuf);
impl Reserve {
    fn take(path: &Path) -> io::Result<Self> {
        let reserve = Self(path.with_extension("reserve"));
        File::create_new(&reserve.0)?.write_all(&[0; RESERVE])?;
        Ok(reserve)
    }
}
impl Drop for Reserve {
    fn drop(&mut self) {
        let _ = remove_file(&self.0);
    }
}

/// Looks at the temp quota ahead of the recording, on a thread of its own: it walks the files.
struct Quota {
    asked: u32,
    busy: Arc<AtomicBool>,
    full: Arc<AtomicBool>,
}
impl Quota {
    fn open(studio: &dyn Studio, path: &Path, limit: u32) -> Result<Self, Failure> {
        studio
            .fit(path, HEADER + RESERVE as u64 + QUOTA_STEP.min(limit) as u64)
            .map_err(Failure::Quota)?;
        Ok(Self {
            asked: 0,
            busy: Arc::default(),
            full: Arc::default(),
        })
    }
    fn look(&mut self, studio: &Arc<dyn Studio>, path: &Path, written: u32, limit: u32) {
        if written - self.asked < QUOTA_STEP || self.busy.swap(true, Ordering::AcqRel) {
            return;
        }
        self.asked = written;
        // Two steps ahead: the recording goes on while the look runs.
        let bytes = HEADER + RESERVE as u64 + (written + 2 * QUOTA_STEP).min(limit) as u64;
        let (studio, path) = (studio.clone(), path.to_owned());
        let (busy, full) = (self.busy.clone(), self.full.clone());
        let looked = std::thread::Builder::new()
            .name("lx-record-quota".into())
            .spawn(move || {
                if studio.fit(&path, bytes).is_err() {
                    full.store(true, Ordering::Release);
                }
                busy.store(false, Ordering::Release);
            });
        if looked.is_err() {
            self.busy.store(false, Ordering::Release);
        }
    }
    fn is_full(&self) -> bool {
        self.full.load(Ordering::Acquire)
    }
}

// Four second-order Butterworth sections attenuate frequencies that would fold
// into the speech band. Prime with the first sample to avoid a DC startup click.
struct LowPass {
    b: f64,
    a1: f64,
    a2: f64,
    z1: f64,
    z2: f64,
}

impl LowPass {
    fn new(k: f64, section: usize, first: f64) -> Self {
        let damping = 2. * (std::f64::consts::PI * (2 * section + 1) as f64 / 16.).cos();
        let norm = 1. / (1. + k * damping + k * k);
        let b = k * k * norm;
        let a2 = (1. - k * damping + k * k) * norm;
        Self {
            b,
            a1: 2. * (k * k - 1.) * norm,
            a2,
            z1: first * (1. - b),
            z2: first * (b - a2),
        }
    }
    fn push(&mut self, x: f64) -> f64 {
        let y = self.b * x + self.z1;
        self.z1 = 2. * self.b * x - self.a1 * y + self.z2;
        self.z2 = self.b * x - self.a2 * y;
        y
    }
}

// Integrate each piecewise constant sample over the destination interval.
// Carry the fractional frame across native buffers, including 44.1 kHz input.
#[derive(Default)]
struct Converter {
    rate: u32,
    phase: u32,
    sum: f64,
    filter: Option<[LowPass; 4]>,
}
impl Converter {
    fn convert(
        &mut self,
        pcm: &[u8],
        rate: u32,
        channels: usize,
        out: u32,
    ) -> Result<Vec<u8>, Failure> {
        if !(8000..=192000).contains(&rate)
            || !(1..=32).contains(&channels)
            || pcm.is_empty()
            || !pcm.len().is_multiple_of(channels * 2)
        {
            return Err(Failure::Io("unreadable audio format".into()));
        }
        if rate != self.rate {
            *self = Self {
                rate,
                ..Self::default()
            }
        }
        let mut bytes =
            Vec::with_capacity((pcm.len() / channels * out as usize / rate as usize) + 2);
        for frame in pcm.chunks_exact(channels * 2) {
            let sample = frame
                .as_chunks::<2>()
                .0
                .iter()
                .map(|b| i16::from_le_bytes(*b) as f64)
                .sum::<f64>()
                / channels as f64;
            let sample = if rate > out {
                let stages = self.filter.get_or_insert_with(|| {
                    let k = (std::f64::consts::PI * 0.42 * out as f64 / rate as f64).tan();
                    std::array::from_fn(|i| LowPass::new(k, i, sample))
                });
                stages.iter_mut().fold(sample, |x, stage| stage.push(x))
            } else {
                sample
            };
            let mut left = out;
            while left > 0 {
                let n = left.min(rate - self.phase);
                self.sum += sample * n as f64;
                self.phase += n;
                left -= n;
                if self.phase == rate {
                    bytes.extend_from_slice(
                        &((self.sum / rate as f64).round() as i16).to_le_bytes(),
                    );
                    self.phase = 0;
                    self.sum = 0.;
                }
            }
        }
        Ok(bytes)
    }
}

fn header(rate: u32, len: u32) -> [u8; 44] {
    let mut h = *b"RIFF____WAVEfmt \x10\0\0\0\x01\0\x01\0________\x02\0\x10\0data____";
    for (offset, n) in [(4, len + 36), (24, rate), (28, rate * 2), (40, len)] {
        h[offset..offset + 4].copy_from_slice(&n.to_le_bytes())
    }
    h
}

enum Packet {
    Audio(u32, usize, Vec<u8>, u64, Instant),
    Status(RecordStatus),
}

/// Captured audio waiting for the disk, bounded by its playing time.
#[derive(Default)]
struct Queue {
    micros: AtomicU64,
    /// It overflowed: what comes after the gap is refused, so the file has none.
    lost: AtomicBool,
}
impl Queue {
    fn admit(&self, rate: u32, channels: usize, bytes: usize) -> Option<u64> {
        let bytes_per_second = (rate as u64 * channels as u64 * 2).max(1);
        let micros = bytes as u64 * 1_000_000 / bytes_per_second;
        if self.lost.load(Ordering::Acquire) {
            return None;
        }
        let queued = self.micros.fetch_add(micros, Ordering::AcqRel) + micros;
        if queued > QUEUE.as_micros() as u64 {
            self.lost.store(true, Ordering::Release);
            return None;
        }
        Some(micros)
    }
}

struct Capture {
    studio: Arc<dyn Studio>,
    rate: u32,
    /// Bytes of samples at most.
    limit: u32,
    turn: Arc<Turn>,
    previous: Option<Arc<Turn>>,
    feed: Arc<Feed>,
}
impl Capture {
    fn run(&self) {
        let _lease = Lease(&self.turn);
        let mut written = 0;
        let outcome = self.record(&mut written);
        self.feed.finish(&self.turn, written, outcome);
    }
    fn record(&self, written: &mut u32) -> Result<Clip, Failure> {
        loop {
            self.still_wanted()?;
            match &self.previous {
                Some(previous) if !previous.released_within(POLL) => {}
                _ => break,
            }
        }
        let path = self
            .studio
            .output_path()
            .map_err(|error| Failure::Io(error.message().to_owned()))?;
        let result = self.write(&path, written);
        if result.is_err() {
            locked(&self.feed.reader).take();
            let _ = remove_file(path);
        }
        result
    }
    /// Before the microphone opens there is nothing to keep.
    fn still_wanted(&self) -> Result<(), Failure> {
        match self.turn.action() {
            STOP | CANCEL => Err(Failure::Aborted),
            HIDDEN => Err(Failure::Hidden),
            _ if !self.studio.is_shown() => Err(Failure::Hidden),
            _ => Ok(()),
        }
    }
    fn write(&self, path: &Path, written: &mut u32) -> Result<Clip, Failure> {
        let studio = &self.studio;
        let mut quota = Quota::open(&**studio, path, self.limit)?;
        let mut file = File::create_new(path)?;
        studio.write(&mut file, path, 0, &header(self.rate, 0))?;
        let reserve = Reserve::take(path)?;
        *locked(&self.feed.reader) = Some(File::open(path)?);
        self.still_wanted()?;

        let (tx, rx) = mpsc::channel();
        let queue = Arc::new(Queue::default());
        let status = tx.clone();
        let notice = Arc::new(Mutex::<Notice>::default());
        let opening = notice.clone();
        let id = lingxia_messaging::register_handler(move |event| {
            let word = event.into_result().unwrap_or_default();
            let word = RecordStatus::from_native(&word);
            // Here, so the players have made way before the input takes the audio.
            if word == RecordStatus::Opening {
                Notice::give(&opening);
            }
            let _ = status.send(Packet::Status(word));
        });
        let admission = queue.clone();
        attach_pcm(
            id,
            Arc::new(move |rate, channels, pcm| {
                admission
                    .admit(rate, channels, pcm.len())
                    .is_some_and(|micros| {
                        tx.send(Packet::Audio(rate, channels, pcm, micros, Instant::now()))
                            .is_ok()
                    })
            }),
        );
        let mut input = Some(Input {
            studio: &**studio,
            turn: &self.turn,
            id,
            resume: true,
            notice,
        });
        studio
            .send(&AudioCommand::RecordStart { id })
            .map_err(|error| Failure::Io(error.message().to_owned()))?;

        let mut converter = Converter::default();
        let mut meter = Meter::new(self.rate, Instant::now());
        let mut opened = false;
        let mut heard = Instant::now();
        let mut stopped = None;
        let mut ending = None;
        let mut full = None;
        let ended = loop {
            let action = self.turn.action();
            if action == CANCEL {
                return Err(Failure::Aborted);
            }
            if action == STOP && stopped.is_none() {
                stopped = Some(Instant::now());
            }
            let tail = *written > 0
                && stopped.is_some_and(|since| heard < since && since.elapsed() < TAIL);
            ending = ending.or(match action {
                STOP if !tail => Some(End::Stop),
                HIDDEN => Some(End::AppHidden),
                _ if !studio.is_shown() => Some(End::AppHidden),
                _ if queue.lost.load(Ordering::Acquire) => Some(End::InputLost),
                _ if quota.is_full() => Some(End::StorageFull),
                _ => None,
            });
            // Stop the input first, then write every packet it already handed over.
            let packet = if let Some(reason) = ending {
                drop(input.take());
                match rx.try_recv() {
                    Ok(packet) => packet,
                    Err(_) => break reason,
                }
            } else {
                let now = Instant::now();
                if let Some(peak) = meter.take(now) {
                    self.feed.publish(*written, Some(peak));
                }
                match rx.recv_timeout(meter.wait(now)) {
                    Ok(packet) => packet,
                    Err(RecvTimeoutError::Disconnected) => break End::InputLost,
                    Err(RecvTimeoutError::Timeout) => {
                        // A permission prompt may stay up as long as it likes.
                        if *written > 0 && heard.elapsed() > INPUT_PATIENCE
                            || *written == 0 && opened && heard.elapsed() > OPEN_PATIENCE
                        {
                            ending = Some(End::InputLost);
                        }
                        continue;
                    }
                }
            };
            let (hz, channels, pcm, micros, arrived) = match packet {
                Packet::Audio(hz, channels, pcm, micros, at) => (hz, channels, pcm, micros, at),
                Packet::Status(RecordStatus::Opening) => {
                    opened = true;
                    heard = Instant::now();
                    continue;
                }
                Packet::Status(_) if ending.is_some() => continue,
                Packet::Status(status) => {
                    let interrupted = status == RecordStatus::Interrupted;
                    if let Some(input) = &mut input {
                        input.resume = !interrupted;
                    }
                    if *written == 0 {
                        return Err(match status {
                            RecordStatus::Denied => Failure::Denied,
                            RecordStatus::Missing => Failure::Missing,
                            RecordStatus::Interrupted => Failure::Interrupted,
                            _ => Failure::Io("the microphone did not open".into()),
                        });
                    }
                    ending = Some(if interrupted {
                        End::Interrupted
                    } else {
                        End::InputLost
                    });
                    continue;
                }
            };
            heard = arrived;
            let mut bytes = match converter.convert(&pcm, hz, channels, self.rate) {
                Ok(bytes) => bytes,
                Err(failure) if *written == 0 => return Err(failure),
                Err(_) => break End::InputLost,
            };
            bytes.truncate((self.limit - *written) as usize);
            if !bytes.is_empty() {
                let offset = HEADER + *written as u64;
                if let Err(error) = studio.write(&mut file, path, offset, &bytes) {
                    full = Some(Failure::from(error));
                    break End::StorageFull;
                }
                meter.push(*written, &bytes);
                let chunk = self.rate / 5;
                let before = *written;
                *written += bytes.len() as u32;
                if before == 0 || before / chunk != *written / chunk {
                    self.feed.publish(*written, None);
                }
                quota.look(studio, path, *written, self.limit);
            }
            queue.micros.fetch_sub(micros, Ordering::AcqRel);
            if *written == self.limit {
                break End::MaxDuration;
            }
        };
        drop(input);
        if self.turn.action() == CANCEL {
            return Err(Failure::Aborted);
        }
        if *written == 0 {
            return Err(match ended {
                End::Stop => Failure::Aborted,
                End::AppHidden => Failure::Hidden,
                _ => full.unwrap_or_else(|| Failure::Io("the microphone sent nothing".into())),
            });
        }
        drop(reserve);
        // A write that failed halfway leaves a tail no reader was told of.
        file.set_len(HEADER + *written as u64)?;
        studio.write(&mut file, path, 0, &header(self.rate, *written))?;
        drop(file);
        let uri = studio
            .register(path)
            .map_err(|error| Failure::Io(error.message().to_owned()))?;
        Ok(Clip {
            uri,
            path: path.to_owned(),
            ended,
        })
    }
}

/// Take the microphone and start the capture thread. Without it, the feed says why.
fn start(studio: Arc<dyn Studio>, rate: u32, duration_ms: u32) -> (Option<Arc<Turn>>, Arc<Feed>) {
    let feed = Arc::new(Feed::default());
    let (turn, previous) = match Turn::take() {
        Ok(taken) => taken,
        Err(failure) => {
            feed.finish(&Turn::default(), 0, Err(failure));
            return (None, feed);
        }
    };
    let capture = Capture {
        studio,
        rate,
        limit: duration_ms * (rate / 1000) * 2,
        turn: turn.clone(),
        previous,
        feed: feed.clone(),
    };
    let spawned = std::thread::Builder::new()
        .name("lx-record".into())
        .spawn(move || capture.run());
    if let Err(error) = spawned {
        drop(Lease(&turn));
        feed.finish(&turn, 0, Err(Failure::Io(error.to_string())));
    }
    (Some(turn), feed)
}

/// Starts a recording of checked options, or with `open` false only says whether it may.
fn begin(ctx: JSContext, rate: u32, duration_ms: u32, open: bool) -> JSResult<Option<JSObject>> {
    if !crate::capability::exposes(&ctx, "audio") {
        return Err(super::unsupported_audio_error());
    }
    if !crate::capability::exposes(&ctx, "audio.record") {
        return Err(crate::i18n::js_error_from_business_code_with_detail(
            6000,
            "this lxapp may not record: the host lists it in `capabilities.audioRecord`, or its registry grant names `microphone`",
        ));
    }
    if !open {
        return Ok(None);
    }
    let app = AudioContextService::get(&ctx)?.app;
    let (turn, feed) = start(app, rate, duration_ms);
    let control = turn.map(|turn| Rc::new(Control(turn)));
    if let Some(control) = &control {
        track(&ctx, &(control.clone() as Rc<dyn OwnedAudio>));
        if let Some(service) = ctx.get_service::<AudioContextService>() {
            *service.recording.borrow_mut() = Rc::downgrade(control);
        }
    }
    let handle = JSObject::new(&ctx);
    let ending = feed.clone();
    handle.set(
        "end",
        JSFunc::new(&ctx, move |cancel: bool| -> JSResult<()> {
            match &control {
                Some(control) if cancel => ending.cancel(&control.0),
                Some(control) => control.0.end(STOP),
                None => {}
            }
            Ok(())
        })?,
    )?;
    let updates = feed.clone();
    handle.set(
        "next",
        JSFunc::new(&ctx, move |ctx: JSContext| {
            let updates = updates.clone();
            async move {
                let update = updates.next().await;
                let result = JSObject::new(&ctx);
                if let Some(outcome) = update.outcome {
                    let clip = outcome.map_err(Failure::error)?;
                    result.set("path", clip.uri)?;
                    result.set("endedBy", clip.ended.as_str())?;
                } else if let Some((at, peak)) = update.meter {
                    result.set("metered", at)?;
                    result.set("level", peak as f64 / 32768.)?;
                }
                result.set("bytes", update.bytes)?;
                Ok::<_, RongJSError>(result)
            }
        })?,
    )?;
    handle.set(
        "read",
        JSFunc::new(&ctx, move |ctx: JSContext, offset: u32, len: u32| {
            let feed = feed.clone();
            async move {
                let bytes = tokio::task::spawn_blocking(move || -> Result<_, Failure> {
                    let mut guard = locked(&feed.reader);
                    let file = guard.as_mut().ok_or(Failure::Aborted)?;
                    file.seek(SeekFrom::Start(HEADER + offset as u64))?;
                    let mut bytes = vec![0; len.min(4800) as usize];
                    file.read_exact(&mut bytes)?;
                    Ok(bytes)
                })
                .await
                .map_err(|error| Failure::Io(error.to_string()).error())?
                .map_err(Failure::error)?;
                JSArrayBuffer::from_bytes_owned(&ctx, bytes)
            }
        })?,
    )?;
    Ok(Some(handle))
}

pub(super) fn hide(service: &AudioContextService) {
    if let Some(control) = service.recording.borrow().upgrade() {
        control.0.end(HIDDEN);
    }
}

pub(super) fn install(ctx: &JSContext, audio: &JSObject) -> JSResult<()> {
    let factory: JSFunc = ctx.eval(Source::from_bytes(include_str!("record.js")))?;
    let abort = JSFunc::new(
        ctx,
        |ctx: JSContext, signal: Optional<JSObject>| -> JSResult<()> {
            Err(match signal.0 {
                Some(signal) => crate::task_object::signal_abort_error(&ctx, &signal),
                None => crate::task_object::abort_error(),
            })
        },
    )?;
    let taken = JSFunc::new(ctx, || -> JSResult<()> {
        Err(HostError::new(
            rong::error::E_INVALID_STATE,
            "a recording has one reader of its chunks",
        )
        .into())
    })?;
    let invalid = JSFunc::new(ctx, |detail: String| -> JSResult<()> {
        Err(crate::i18n::js_invalid_parameter_error(format!(
            "audio.record {detail}"
        )))
    })?;
    let watch = crate::callback::watcher(ctx, "lx.audio.record().state.watch")?;
    let record: JSFunc = factory.call(
        None,
        (JSFunc::new(ctx, begin)?, abort, taken, invalid, watch),
    )?;
    audio.set("record", record)?;
    Ok(())
}

#[cfg(test)]
mod tests;
