use super::*;
use futures::executor::block_on;
use lingxia_media::audio::AudioErrorCode;
use lingxia_platform::fake::{Call, FakePlatform};
use lingxia_platform::traits::audio::{AudioEvent, deliver_pcm};

/// The microphone is one per process, and so are these tests.
static ALONE: Mutex<()> = Mutex::new(());

struct Fake {
    platform: FakePlatform,
    dir: tempfile::TempDir,
    shown: AtomicBool,
    /// Samples the device still takes, in bytes.
    disk: AtomicU64,
    /// The temp limit, and how long a look at it takes.
    temp: AtomicU64,
    look: Mutex<Duration>,
}

impl Studio for Fake {
    fn send(&self, command: &AudioCommand) -> Result<(), Error> {
        AudioBackend::send(&self.platform, command)
    }
    fn is_shown(&self) -> bool {
        self.shown.load(Ordering::Acquire)
    }
    fn output_path(&self) -> Result<PathBuf, Error> {
        let name = format!("{}.wav", uuid::Uuid::new_v4());
        Ok(self.dir.path().join(name))
    }
    fn fit(&self, _path: &Path, bytes: u64) -> Result<(), AudioError> {
        let look = *locked(&self.look);
        std::thread::sleep(look);
        if bytes > self.temp.load(Ordering::Acquire) {
            let code = AudioErrorCode::StorageQuota {
                used_bytes: None,
                requested_bytes: Some(bytes),
            };
            return Err(AudioError::new(code, "full"));
        }
        Ok(())
    }
    fn write(&self, file: &mut File, path: &Path, offset: u64, bytes: &[u8]) -> io::Result<()> {
        let end = HEADER + self.disk.load(Ordering::Acquire);
        file.seek(SeekFrom::Start(offset))?;
        if offset > 0 && offset + bytes.len() as u64 > end {
            // A full device takes part of a write.
            file.write_all(&bytes[..end.saturating_sub(offset) as usize])?;
            return Err(io::ErrorKind::StorageFull.into());
        }
        let full = file.metadata()?.len() >= end;
        if full && path.with_extension("reserve").exists() {
            return Err(io::ErrorKind::StorageFull.into());
        }
        file.write_all(bytes)
    }
    fn register(&self, path: &Path) -> Result<String, Error> {
        Ok(format!("lx://temp/{}", path.display()))
    }
}

impl Fake {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            platform: FakePlatform::default(),
            dir: tempfile::tempdir().unwrap(),
            shown: AtomicBool::new(true),
            disk: AtomicU64::new(1 << 40),
            temp: AtomicU64::new(1 << 40),
            look: Mutex::default(),
        })
    }
    fn commands(&self) -> Vec<serde_json::Value> {
        let calls = self.platform.calls();
        calls
            .iter()
            .filter_map(|call| match call {
                Call::AudioSend { command } => serde_json::from_str(command).ok(),
                _ => None,
            })
            .collect()
    }
    /// The id of the `nth` recording native was told to start.
    fn started(&self, nth: usize) -> u64 {
        within(|| {
            let commands = self.commands();
            let mut starts = commands.iter().filter(|c| c["op"] == "record.start");
            starts.nth(nth)?["id"].as_u64()
        })
    }
    fn files(&self) -> usize {
        std::fs::read_dir(self.dir.path()).unwrap().count()
    }
}

fn within<T>(mut look: impl FnMut() -> Option<T>) -> T {
    let start = Instant::now();
    loop {
        if let Some(found) = look() {
            return found;
        }
        assert!(start.elapsed() < Duration::from_secs(5), "nothing came");
        std::thread::sleep(Duration::from_millis(2));
    }
}

struct Session {
    turn: Option<Arc<Turn>>,
    feed: Arc<Feed>,
}

fn record(fake: &Arc<Fake>, rate: u32) -> Session {
    let (turn, feed) = start(fake.clone(), rate, 60_000);
    Session { turn, feed }
}

impl Session {
    fn ask(&self, action: u8) {
        self.turn.as_ref().unwrap().end(action);
    }
    fn cancel(&self) {
        self.feed.cancel(self.turn.as_ref().unwrap());
    }
    fn outcome(&self) -> (u32, Result<Clip, Failure>) {
        loop {
            let update = block_on(self.feed.next());
            if let Some(outcome) = update.outcome {
                return (update.bytes, outcome);
            }
        }
    }
    /// Wait until every sample handed over is in the file.
    fn written(&self, bytes: u32) {
        loop {
            let update = block_on(self.feed.next());
            assert!(update.outcome.is_none(), "{:?}", update.outcome);
            if update.bytes >= bytes {
                return;
            }
        }
    }
}

/// `ms` of a steady level at 48 kHz, as natives send it.
fn hear(id: u64, level: i16, ms: usize) -> bool {
    deliver_pcm(id, 48_000, 1, level.to_le_bytes().repeat(48 * ms))
}

fn say(id: u64, word: &str) {
    lingxia_messaging::invoke_callback(id, Ok(word.into()));
}

/// The file is a whole WAV of the samples the recording reported.
fn check_clip(clip: &Clip, bytes: u32, rate: u32, ended: End) {
    assert_eq!(clip.ended, ended);
    let file = std::fs::read(&clip.path).unwrap();
    assert_eq!(file.len() as u32, 44 + bytes);
    assert_eq!(file[..44], header(rate, bytes));
    assert!(!clip.path.with_extension("reserve").exists());
}

#[test]
fn stop_keeps_every_sample_handed_over() {
    let _alone = locked(&ALONE);
    for rate in [16_000, 24_000] {
        let fake = Fake::new();
        let session = record(&fake, rate);
        let id = fake.started(0);
        say(id, "opening");
        for _ in 0..25 {
            assert!(hear(id, 1000, 10));
        }
        session.ask(STOP);
        let (bytes, clip) = session.outcome();
        assert_eq!(bytes, rate * 2 / 4);
        check_clip(&clip.unwrap(), bytes, rate, End::Stop);
        assert!(!hear(id, 1000, 10));
        assert_eq!(fake.commands().last().unwrap()["op"], "record.stop");
    }
}

#[test]
fn stop_waits_for_the_packet_being_filled() {
    let _alone = locked(&ALONE);
    let fake = Fake::new();
    let session = record(&fake, 16_000);
    let id = fake.started(0);
    hear(id, 1000, 100);
    session.written(3200);
    session.ask(STOP);
    std::thread::sleep(TAIL / 3);
    assert!(hear(id, 1000, 100));
    // That one ended it: no second packet is waited for.
    within(|| (!hear(id, 1000, 100)).then_some(()));
    let (bytes, clip) = session.outcome();
    assert!(bytes >= 6400);
    check_clip(&clip.unwrap(), bytes, 16_000, End::Stop);
}

#[test]
fn stop_ends_without_another_packet() {
    let _alone = locked(&ALONE);
    let fake = Fake::new();
    let session = record(&fake, 16_000);
    hear(fake.started(0), 1000, 100);
    session.written(3200);
    let asked = Instant::now();
    session.ask(STOP);
    let (bytes, clip) = session.outcome();
    assert!(asked.elapsed() < TAIL * 4);
    check_clip(&clip.unwrap(), bytes, 16_000, End::Stop);
}

#[test]
fn the_duration_limit_ends_it_on_the_sample() {
    let _alone = locked(&ALONE);
    let fake = Fake::new();
    let (turn, feed) = start(fake.clone(), 16_000, 130);
    let id = fake.started(0);
    hear(id, 1000, 200);
    let (bytes, clip) = Session { turn, feed }.outcome();
    assert_eq!(bytes, 130 * 32);
    check_clip(&clip.unwrap(), bytes, 16_000, End::MaxDuration);
}

#[test]
fn what_ends_a_recording_from_outside_keeps_the_clip() {
    let _alone = locked(&ALONE);
    for (word, ended) in [
        ("denied", End::InputLost),
        ("missing", End::InputLost),
        ("failed", End::InputLost),
        ("interrupted", End::Interrupted),
    ] {
        let fake = Fake::new();
        let session = record(&fake, 16_000);
        let id = fake.started(0);
        hear(id, 1000, 100);
        say(id, word);
        let (bytes, clip) = session.outcome();
        assert_eq!(bytes, 3200);
        check_clip(&clip.unwrap(), bytes, 16_000, ended);
    }
    for hide in [
        (|fake, _| fake.shown.store(false, Ordering::Release)) as fn(&Fake, &Session),
        |_, session| session.ask(HIDDEN),
    ] {
        let fake = Fake::new();
        let session = record(&fake, 16_000);
        hear(fake.started(0), 1000, 100);
        session.written(3200);
        hide(&fake, &session);
        let (bytes, clip) = session.outcome();
        check_clip(&clip.unwrap(), bytes, 16_000, End::AppHidden);
    }
}

#[test]
fn the_same_before_the_first_sample_says_why() {
    let _alone = locked(&ALONE);
    let fail = |word: &str| {
        let fake = Fake::new();
        let session = record(&fake, 16_000);
        let id = fake.started(0);
        say(id, word);
        let (_, outcome) = session.outcome();
        assert_eq!(fake.files(), 0);
        outcome.unwrap_err()
    };
    assert!(matches!(fail("denied"), Failure::Denied));
    assert!(matches!(fail("missing"), Failure::Missing));
    assert!(matches!(fail("failed"), Failure::Io(_)));
    assert!(matches!(fail("interrupted"), Failure::Interrupted));

    let fake = Fake::new();
    fake.shown.store(false, Ordering::Release);
    let (_, outcome) = record(&fake, 16_000).outcome();
    assert!(matches!(outcome, Err(Failure::Hidden)));
    assert!(fake.commands().is_empty());
}

#[test]
fn players_make_way_only_once_the_input_opens() {
    let _alone = locked(&ALONE);
    let hearing = |words: &[&str]| {
        let fake = Fake::new();
        let mut events = AudioBackend::attach(&fake.platform).unwrap();
        let session = record(&fake, 16_000);
        let id = fake.started(0);
        for word in words {
            say(id, word);
        }
        let _ = session.outcome();
        let mut heard = Vec::new();
        while let Some(event) = events.try_next() {
            if let AudioEvent::Recording {
                active,
                should_resume,
            } = event
            {
                heard.push((active, should_resume));
            }
        }
        heard
    };
    assert_eq!(hearing(&["denied"]), []);
    assert_eq!(
        hearing(&["opening", "failed"]),
        [(true, false), (false, true)]
    );
    assert_eq!(
        hearing(&["opening", "interrupted"]),
        [(true, false), (false, false)]
    );
}

#[test]
fn a_full_device_keeps_what_it_took() {
    let _alone = locked(&ALONE);
    let fake = Fake::new();
    fake.disk.store(5000, Ordering::Release);
    let session = record(&fake, 16_000);
    let id = fake.started(0);
    hear(id, 1000, 100);
    hear(id, 1000, 100);
    let (bytes, clip) = session.outcome();
    assert_eq!(bytes, 3200);
    check_clip(&clip.unwrap(), bytes, 16_000, End::StorageFull);

    let fake = Fake::new();
    fake.disk.store(100, Ordering::Release);
    let session = record(&fake, 16_000);
    hear(fake.started(0), 1000, 100);
    assert!(matches!(session.outcome().1, Err(Failure::Full(_))));
    assert_eq!(fake.files(), 0);
}

#[test]
fn a_full_temp_limit_keeps_the_clip_and_refuses_a_new_one() {
    let _alone = locked(&ALONE);
    let fake = Fake::new();
    fake.temp.store(300_000, Ordering::Release);
    let session = record(&fake, 16_000);
    let id = fake.started(0);
    // Samples come until the look that fails ends it.
    within(|| {
        std::thread::sleep(Duration::from_millis(10));
        (!hear(id, 1000, 500)).then_some(())
    });
    let (bytes, clip) = session.outcome();
    assert!(bytes >= QUOTA_STEP);
    check_clip(&clip.unwrap(), bytes, 16_000, End::StorageFull);

    fake.temp.store(1000, Ordering::Release);
    let (_, outcome) = record(&fake, 16_000).outcome();
    assert!(matches!(outcome, Err(Failure::Quota(_))));
}

#[test]
fn a_slow_look_at_the_temp_limit_does_not_end_it() {
    let _alone = locked(&ALONE);
    let fake = Fake::new();
    let session = record(&fake, 16_000);
    let id = fake.started(0);
    *locked(&fake.look) = Duration::from_secs(1);
    hear(id, 1000, 4500);
    session.written(4500 * 32);
    hear(id, 1000, 4500);
    session.written(9000 * 32);
    let start = Instant::now();
    session.ask(STOP);
    let (bytes, clip) = session.outcome();
    assert!(start.elapsed() < Duration::from_millis(500));
    check_clip(&clip.unwrap(), bytes, 16_000, End::Stop);
}

#[test]
fn a_new_recording_waits_for_an_ending_one_and_is_refused_by_a_live_one() {
    let _alone = locked(&ALONE);
    let fake = Fake::new();
    for (nth, end) in [Session::cancel, |session: &Session| session.ask(STOP)]
        .into_iter()
        .enumerate()
    {
        let first = record(&fake, 16_000);
        let id = fake.started(2 * nth);
        hear(id, 1000, 100);
        first.written(3200);
        assert!(matches!(
            record(&fake, 16_000).outcome().1,
            Err(Failure::InUse)
        ));
        end(&first);
        let second = record(&fake, 16_000);
        let next = fake.started(2 * nth + 1);
        let commands = fake.commands();
        let at = |op: &str, id: u64| {
            commands
                .iter()
                .position(|c| c["op"] == op && c["id"] == id)
                .unwrap()
        };
        assert!(at("record.stop", id) < at("record.start", next));
        hear(next, 1000, 100);
        second.ask(STOP);
        let (bytes, clip) = second.outcome();
        check_clip(&clip.unwrap(), bytes, 16_000, End::Stop);
        assert_eq!(first.outcome().1.is_ok(), nth == 1);
    }
}

#[test]
fn nothing_records_after_an_ending_asked_while_it_opens() {
    let _alone = locked(&ALONE);
    for end in [Session::cancel, |session: &Session| session.ask(STOP)] {
        let fake = Fake::new();
        let session = record(&fake, 16_000);
        let id = fake.started(0);
        end(&session);
        assert!(matches!(session.outcome().1, Err(Failure::Aborted)));
        assert_eq!(fake.commands().last().unwrap()["op"], "record.stop");
        // The prompt is answered late.
        say(id, "opening");
        assert!(!hear(id, 1000, 100));
        assert_eq!(fake.files(), 0);
    }
}

#[test]
fn cancel_discards_a_finished_clip_logic_has_not_received() {
    let _alone = locked(&ALONE);
    let fake = Fake::new();
    let session = record(&fake, 16_000);
    hear(fake.started(0), 1000, 100);
    session.ask(STOP);
    within(|| locked(&session.feed.undelivered).is_some().then_some(()));
    assert_eq!(fake.files(), 1);
    session.cancel();
    assert_eq!(fake.files(), 0);
}

#[test]
fn levels_come_every_50_ms_whatever_the_packet_size() {
    for rate in [16_000, 24_000] {
        let slice = rate as usize / 10;
        // 40 slices, each quiet but for one peak.
        let pcm: Vec<u8> = (0..40u16)
            .flat_map(|n| {
                let mut slice = vec![0; slice];
                slice[40..42].copy_from_slice(&(-100 * (n as i16 + 1)).to_le_bytes());
                slice
            })
            .collect();
        for packet_ms in [10, 50, 100] {
            let start = Instant::now();
            let mut meter = Meter::new(rate, start);
            let mut heard = Vec::new();
            for (index, packet) in pcm.chunks(rate as usize / 500 * packet_ms).enumerate() {
                let sent = index * rate as usize / 500 * packet_ms;
                meter.push(sent as u32, packet);
                for ms in 0..packet_ms {
                    let now = Duration::from_millis((index * packet_ms + ms) as u64);
                    heard.extend(meter.take(start + now).map(|level| (now, level)));
                }
            }
            assert!(heard.len() >= 39, "{packet_ms} ms: {}", heard.len());
            for (n, (_, (at, peak))) in heard.iter().enumerate() {
                assert_eq!(*at as usize, slice * (n + 1));
                assert_eq!(*peak, 100 * (n as u16 + 1));
            }
            for pair in heard.windows(2) {
                assert_eq!(pair[1].0 - pair[0].0, TICK);
            }
        }
    }
}

#[test]
fn a_peak_logic_was_too_busy_for_reaches_it_with_the_next_update() {
    let feed = Feed::default();
    feed.publish(1600, Some((1600, 9000)));
    feed.publish(3200, Some((3200, 20)));
    let update = block_on(feed.next());
    assert_eq!((update.bytes, update.meter), (3200, Some((3200, 9000))));
}

#[test]
fn the_queue_holds_seconds_not_packets() {
    for (rate, channels, packet_ms) in [(48_000, 1, 10), (48_000, 2, 100), (16_000, 1, 50)] {
        let queue = Queue::default();
        let bytes = rate as usize / 1000 * packet_ms * channels * 2;
        let held = (0..10_000)
            .take_while(|_| queue.admit(rate, channels, bytes).is_some())
            .count();
        assert_eq!(held * packet_ms, QUEUE.as_millis() as usize);
        assert!(queue.admit(rate, channels, 2).is_none());
    }
}

#[test]
fn attenuate_out_of_band_tones() {
    for out in [16000, 24000] {
        let amplitude = |hz: f64| {
            let pcm: Vec<_> = (0..4800)
                .flat_map(|i| {
                    ((10000. * (std::f64::consts::TAU * hz * i as f64 / 48000.).sin()) as i16)
                        .to_le_bytes()
                })
                .collect();
            let bytes = Converter::default().convert(&pcm, 48000, 1, out).unwrap();
            bytes
                .as_chunks::<2>()
                .0
                .iter()
                .skip(100)
                .map(|b| i16::from_le_bytes(*b).unsigned_abs())
                .max()
                .unwrap()
        };
        assert!(amplitude(1000.) > 9000);
        assert!(amplitude(16000.) < 300);
    }
}

#[test]
fn downmix_and_resample_across_packets() {
    for rate in [16000, 24000] {
        let mut converter = Converter::default();
        let mut bytes = Vec::new();
        for packet in [1, 400, 40] {
            bytes.extend(
                converter
                    .convert(&[2, 0, 4, 0].repeat(packet), 44100, 2, rate)
                    .unwrap(),
            );
        }
        assert_eq!(bytes, [3, 0].repeat(rate as usize / 100));
        let h = header(rate, bytes.len() as u32);
        assert_eq!(&h[40..], &(bytes.len() as u32).to_le_bytes());
    }
}
