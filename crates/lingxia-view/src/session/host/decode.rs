//! Image decoding off the View worker, sized to the laid-out box, behind one
//! process-wide LRU. A large photo decodes for seconds in debug builds; on the
//! shared worker it would hold up every page's frames.
use crate::scene::image::{Bitmap, Bucket, ImageError, ImageErrorCode};
use std::collections::HashMap;
use std::hash::BuildHasher;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};

type Job = Box<dyn FnOnce() + Send>;
type Done = Box<dyn FnOnce(Result<Bitmap, ImageError>) + Send>;
/// Whether who asked still wants it, from any thread.
type Wanted = Arc<dyn Fn() -> bool + Send + Sync>;

/// At most this many decodes run at once, process-wide.
const THREADS: usize = 2;
/// Decoded pixels the cache retains across every page; pages hold what they show.
const BUDGET: usize = crate::protocol::limits::DECODED_IMAGE_BYTES;

static POOL: LazyLock<Mutex<Sender<Job>>> =
    LazyLock::new(|| threads("lingxia-view-decode", THREADS));
/// SVGs that take much memory or time to draw, one at a time and in no other image's way.
static LARGE: LazyLock<Mutex<Sender<Job>>> =
    LazyLock::new(|| threads("lingxia-view-decode-large", 1));

fn threads(name: &str, count: usize) -> Mutex<Sender<Job>> {
    let (jobs, queue) = channel::<Job>();
    let queue: Arc<Mutex<Receiver<Job>>> = Arc::new(Mutex::new(queue));
    for index in 0..count {
        let queue = queue.clone();
        let _ = std::thread::Builder::new()
            .name(format!("{name}-{index}"))
            .spawn(move || {
                loop {
                    let job = queue.lock().unwrap_or_else(|p| p.into_inner()).recv();
                    match job {
                        // A job that panics must not take its thread with it.
                        Ok(job) => {
                            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job));
                        }
                        Err(_) => return,
                    }
                }
            });
    }
    Mutex::new(jobs)
}

fn send(pool: &Mutex<Sender<Job>>, job: Job) {
    let _ = pool.lock().unwrap_or_else(|p| p.into_inner()).send(job);
}

/// A decoder panic on page-supplied bytes fails this image, and its waiters hear it.
fn guarded(decode: impl FnOnce() -> Result<Bitmap, ImageError>) -> Result<Bitmap, ImageError> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(decode))
        .unwrap_or_else(|_| Err(failed("the decoder failed on these bytes")))
}

fn failed(why: &str) -> ImageError {
    ImageError::new(ImageErrorCode::Decode, why)
}

/// Bytes the decoder panics on, under test.
#[cfg(test)]
const PANICKING_BYTES: &[u8] = b"test: decoder panic";

static PENDING: AtomicUsize = AtomicUsize::new(0);
static RETAINED_BYTES: AtomicUsize = AtomicUsize::new(0);
static CACHE: LazyLock<Mutex<Cache>> = LazyLock::new(|| Mutex::new(Cache::new(BUDGET)));
/// Keyed per process, so colliding encodings cannot be crafted ahead of time.
static HASH: LazyLock<std::collections::hash_map::RandomState> =
    LazyLock::new(std::collections::hash_map::RandomState::new);

/// The encoded bytes' identity: equal bytes from any page or app share one decode.
/// Process-local: never persisted or sent over the wire.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Key {
    hash: u64,
    len: usize,
}

impl Key {
    pub(crate) fn of(bytes: &[u8]) -> Self {
        Self {
            hash: HASH.hash_one(bytes),
            len: bytes.len(),
        }
    }
}

struct Entry {
    bitmap: Bitmap,
    used: u64,
}

/// The decodes running for one key and who waits on them.
#[derive(Default)]
struct Flight {
    running: usize,
    waiters: Vec<Waiter>,
}

struct Waiter {
    size: Bucket,
    wanted: Wanted,
    done: Done,
}

/// Decoded bitmaps by content and size, least recently used evicted first.
pub(crate) struct Cache {
    entries: HashMap<Key, Vec<Entry>>,
    inflight: HashMap<Key, Flight>,
    bytes: usize,
    budget: usize,
    tick: u64,
    #[cfg(test)]
    decodes: HashMap<Key, usize>,
}

impl Cache {
    pub(crate) fn new(budget: usize) -> Self {
        Self {
            entries: HashMap::new(),
            inflight: HashMap::new(),
            bytes: 0,
            budget,
            tick: 0,
            #[cfg(test)]
            decodes: HashMap::new(),
        }
    }

    /// The smallest cached bitmap that serves `bucket`, now most recently used.
    pub(crate) fn get(&mut self, key: Key, bucket: Bucket) -> Option<Bitmap> {
        self.tick += 1;
        let entry = self
            .entries
            .get_mut(&key)?
            .iter_mut()
            .filter(|entry| entry.bitmap.serves(bucket))
            .min_by_key(|entry| entry.bitmap.byte_len())?;
        entry.used = self.tick;
        Some(entry.bitmap.clone())
    }

    pub(crate) fn insert(&mut self, key: Key, bitmap: Bitmap) {
        let len = bitmap.byte_len();
        if len > self.budget {
            return;
        }
        self.tick += 1;
        let entries = self.entries.entry(key).or_default();
        // The new pixels serve every bucket the content's older decodes served.
        let mut freed = 0;
        entries.retain(|entry| {
            let keep = !entry.bitmap.superseded_by(&bitmap);
            if !keep {
                freed += entry.bitmap.byte_len();
            }
            keep
        });
        self.bytes -= freed;
        entries.push(Entry {
            bitmap,
            used: self.tick,
        });
        self.bytes += len;
        while self.bytes > self.budget {
            let Some((key, index)) = self
                .entries
                .iter()
                .flat_map(|(key, entries)| {
                    entries
                        .iter()
                        .enumerate()
                        .map(move |(index, entry)| (entry.used, *key, index))
                })
                .min_by_key(|(used, ..)| *used)
                .map(|(_, key, index)| (key, index))
            else {
                break;
            };
            let entries = self.entries.get_mut(&key).expect("evicted key");
            self.bytes -= entries.swap_remove(index).bitmap.byte_len();
            if entries.is_empty() {
                self.entries.remove(&key);
            }
        }
    }

    pub(crate) fn bytes(&self) -> usize {
        self.bytes
    }
}

fn cache() -> MutexGuard<'static, Cache> {
    CACHE.lock().unwrap_or_else(|p| p.into_inner())
}

/// Most sources one worker scope remembers; past it the scope starts over.
const SOURCES: usize = 4096;
/// The content each scope's sources last decoded from, so a page's first frame finds pixels
/// another page of its app already decoded before any bytes are fetched.
static SOURCE_KEYS: LazyLock<Mutex<SourceKeys>> = LazyLock::new(Default::default);
/// Content keys by worker scope, then by source.
type SourceKeys = HashMap<Box<str>, HashMap<Box<str>, Key>>;

fn source_keys() -> MutexGuard<'static, SourceKeys> {
    SOURCE_KEYS.lock().unwrap_or_else(|p| p.into_inner())
}

/// `source`, resolved in `scope` (a worker's app session), decoded from `key`'s bytes.
pub(super) fn remember(scope: &str, source: &str, key: Key) {
    let mut scopes = source_keys();
    let sources = scopes.entry(scope.into()).or_default();
    if sources.len() >= SOURCES && !sources.contains_key(source) {
        sources.clear();
    }
    sources.insert(source.into(), key);
}

/// Pixels already decoded for `source` in `scope` that serve `bucket`, if the cache holds them.
pub(crate) fn cached(scope: &str, source: &str, bucket: Bucket) -> Option<Bitmap> {
    let key = *source_keys().get(scope)?.get(source)?;
    cache().get(key, bucket)
}

/// Memory runs low: drop every decode the cache retains; pages keep what they show.
pub(crate) fn release() {
    source_keys().clear();
    let mut cache = cache();
    cache.entries.clear();
    cache.bytes = 0;
    RETAINED_BYTES.store(0, Ordering::Relaxed);
}

/// Decode `bytes` for a box in `bucket` on the pool, or reuse pixels already decoded
/// for that content. `done` runs once, on the pool or on the caller's thread; it gets an error
/// if the drawing would have waited for its turn and is not `wanted` any more.
pub(super) fn decode(
    bytes: Vec<u8>,
    bucket: Bucket,
    wanted: impl Fn() -> bool + Send + Sync + 'static,
    done: impl FnOnce(Result<Bitmap, ImageError>) + Send + 'static,
) {
    decode_for(
        bytes,
        Waiter {
            size: bucket,
            wanted: Arc::new(wanted),
            done: Box::new(done),
        },
    );
}

fn decode_for(bytes: Vec<u8>, waiter: Waiter) {
    let key = Key::of(&bytes);
    let bucket = waiter.size;
    let start = {
        let mut cache = cache();
        if let Some(bitmap) = cache.get(key, bucket) {
            drop(cache);
            (waiter.done)(Ok(bitmap));
            return;
        }
        let flight = cache.inflight.entry(key).or_default();
        // A running decode at this size or larger likely serves this request as well.
        let start = flight.running == 0 || !flight.waiters.iter().any(|w| w.size.covers(bucket));
        flight.waiters.push(waiter);
        flight.running += usize::from(start);
        start
    };
    if !start {
        return;
    }
    PENDING.fetch_add(1, Ordering::AcqRel);
    let job: Job = Box::new(move || {
        let mut large = false;
        let result = guarded(|| {
            #[cfg(test)]
            if bytes.as_slice() == PANICKING_BYTES {
                panic!("test fault while decoding");
            }
            Bitmap::decode_when(&bytes, bucket, || {
                large = true;
                Err(failed("it waits for its turn"))
            })
        });
        if !large {
            return finish(&bytes, key, result);
        }
        // Parsed anew when its turn comes, some seconds more at worst: what waits holds no more
        // than its bytes.
        send(
            &LARGE,
            Box::new(move || {
                if still_wanted(key) {
                    let result = guarded(|| Bitmap::decode_to(&bytes, bucket));
                    finish(&bytes, key, result);
                }
            }),
        );
    });
    send(&POOL, job);
}

/// Sends away who no longer wants the drawing whose turn it is, a closed page for one. False if
/// nobody is left: the decode is over.
fn still_wanted(key: Key) -> bool {
    let asked: Vec<Wanted> = match cache().inflight.get(&key) {
        Some(flight) => flight.waiters.iter().map(|w| w.wanted.clone()).collect(),
        None => Vec::new(),
    };
    // Without the cache's lock: a page takes its own to answer.
    let gone: Vec<Wanted> = asked.into_iter().filter(|wanted| !wanted()).collect();
    let (left, last) = {
        let mut cache = cache();
        let flight = cache.inflight.entry(key).or_default();
        let (left, waiters): (Vec<_>, Vec<_>) = std::mem::take(&mut flight.waiters)
            .into_iter()
            .partition(|w| gone.iter().any(|gone| Arc::ptr_eq(gone, &w.wanted)));
        flight.waiters = waiters;
        let last = flight.waiters.is_empty();
        if last {
            flight.running -= 1;
            if flight.running == 0 {
                cache.inflight.remove(&key);
            }
        }
        (left, last)
    };
    for waiter in left {
        (waiter.done)(Err(failed("nobody waits for it any more")));
    }
    if last {
        PENDING.fetch_sub(1, Ordering::AcqRel);
    }
    !last
}

/// Hands a decode's result to the cache and to whoever waits for it.
fn finish(bytes: &[u8], key: Key, result: Result<Bitmap, ImageError>) {
    let ready = {
        let mut cache = cache();
        #[cfg(test)]
        {
            *cache.decodes.entry(key).or_default() += 1;
        }
        if let Ok(bitmap) = &result {
            cache.insert(key, bitmap.clone());
            RETAINED_BYTES.store(cache.bytes(), Ordering::Relaxed);
        }
        let flight = cache.inflight.entry(key).or_default();
        flight.running -= 1;
        // Bad bytes fail every size; another running decode may serve the rest.
        let (ready, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut flight.waiters)
            .into_iter()
            .partition(|w| result.is_err() || result.as_ref().is_ok_and(|b| b.serves(w.size)));
        flight.waiters = rest;
        // The last decode to finish never leaves a waiter behind: a vector drawn at its own
        // size is smaller than a larger box it seemed to cover, so such a waiter asks again.
        let again = if flight.running == 0 {
            cache
                .inflight
                .remove(&key)
                .map(|f| f.waiters)
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        (ready, again)
    };
    let (ready, again) = ready;
    for waiter in ready {
        (waiter.done)(result.clone());
    }
    for waiter in again {
        decode_for(bytes.to_vec(), waiter);
    }
    PENDING.fetch_sub(1, Ordering::AcqRel);
}

/// Decoded bytes the process cache retains.
pub fn retained_bytes() -> usize {
    RETAINED_BYTES.load(Ordering::Relaxed)
}

/// Decoded bytes and bitmaps the process cache retains.
pub(super) fn retained() -> (usize, usize) {
    let cache = cache();
    (cache.bytes(), cache.entries.values().map(Vec::len).sum())
}

/// How many times `bytes` were decoded in this process.
#[cfg(test)]
pub(crate) fn decodes_of(bytes: &[u8]) -> usize {
    cache().decodes.get(&Key::of(bytes)).copied().unwrap_or(0)
}

/// Tests settle only after every queued decode has handed its result on.
#[cfg(test)]
pub(crate) fn wait_idle() {
    while PENDING.load(Ordering::Acquire) != 0 {
        std::thread::yield_now();
    }
}

/// Occupies every decode thread until `release` fires or drops.
#[cfg(test)]
pub(crate) fn occupy(release: std::sync::mpsc::Receiver<()>) {
    hold(&POOL, THREADS, release);
}

#[cfg(test)]
fn hold(pool: &Mutex<Sender<Job>>, count: usize, release: std::sync::mpsc::Receiver<()>) {
    let release = Arc::new(Mutex::new(release));
    for _ in 0..count {
        let release = release.clone();
        PENDING.fetch_add(1, Ordering::AcqRel);
        let job: Job = Box::new(move || {
            let _ = release.lock().unwrap_or_else(|p| p.into_inner()).recv();
            PENDING.fetch_sub(1, Ordering::AcqRel);
        });
        send(pool, job);
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn a_decoder_panic_fails_its_waiters_and_the_pool_keeps_decoding() {
        let decoded = |bytes: Vec<u8>| {
            let (sent, received) = std::sync::mpsc::channel();
            decode(
                bytes,
                B64,
                || true,
                move |result| {
                    let _ = sent.send(result.map(|_| ()));
                },
            );
            received
                .recv_timeout(std::time::Duration::from_secs(10))
                .expect("the decode answers")
        };
        // Two in a row: the pool has two threads, and each panic must leave its thread alive.
        for _ in 0..2 {
            let error = decoded(PANICKING_BYTES.to_vec()).unwrap_err();
            assert_eq!(error.code, ImageErrorCode::Decode, "{error}");
        }
        assert!(decoded(png(8, 8)).is_ok(), "the pool still decodes");
        assert!(
            decoded(PANICKING_BYTES.to_vec()).is_err(),
            "the failed key is not left waiting"
        );
    }
    use super::*;
    use crate::pixmap::Pixmap;

    /// A vector decoded at its own size answers its waiter: one left waiting would hold its
    /// page's host, and every later request for those bytes would queue behind it.
    #[test]
    fn an_svg_decoded_at_full_size_answers_every_waiter() {
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="31" height="17"><rect width="31" height="17" fill="#0a0"/></svg>"##;
        let (sent, received) = std::sync::mpsc::channel();
        for bucket in [Bucket::FULL, B64] {
            let sent = sent.clone();
            decode(
                svg.to_vec(),
                bucket,
                || true,
                move |result| {
                    let _ = sent.send(result.map(|_| ()));
                },
            );
        }
        for _ in 0..2 {
            received
                .recv_timeout(std::time::Duration::from_secs(10))
                .expect("the decode answers")
                .unwrap();
        }
        assert!(!cache().inflight.contains_key(&Key::of(svg)));
    }

    fn svg(body: &str) -> Vec<u8> {
        format!(r##"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8">{body}</svg>"##)
            .into_bytes()
    }

    /// One that takes more than 32 MB while it draws.
    fn large(fill: &str) -> Vec<u8> {
        svg(&format!(
            r##"<pattern id="p" patternUnits="userSpaceOnUse" width="3000" height="3000"><path fill="{fill}" d="M0 0h8v8h-8z"/></pattern><path fill="url(#p)" d="M0 0h8v8h-8z"/>"##
        ))
    }

    /// An SVG that takes much memory or time to draw waits for the one before it, and the other
    /// images do not wait for either.
    #[test]
    fn large_svgs_take_turns_and_hold_up_no_other_image() {
        let (release, held) = channel();
        hold(&LARGE, 1, held);
        let (sent, received) = channel();
        let ask = |name: &'static str, bytes: Vec<u8>| {
            let sent = sent.clone();
            decode(
                bytes,
                Bucket::FULL,
                || true,
                move |result| {
                    let _ = sent.send((name, result.is_ok()));
                },
            );
        };
        let slow =
            svg(r##"<path stroke="#300" stroke-width="2" stroke-dasharray=".0005" d="M0 4h8"/>"##);
        // One more than there are threads for the others.
        for (name, file) in [
            ("first", large("#100")),
            ("second", large("#200")),
            ("third", slow),
        ] {
            ask(name, file);
        }
        ask("small", png(9, 7));
        let next = || received.recv_timeout(std::time::Duration::from_secs(10));
        assert_eq!(next(), Ok(("small", true)));
        assert!(received.try_recv().is_err(), "a large one drew out of turn");
        drop(release);
        let mut drawn = [(); 3].map(|()| next().unwrap());
        drawn.sort();
        assert_eq!(drawn, [("first", true), ("second", true), ("third", true)]);
    }

    /// A page that closes while its drawings wait does not hold up the next page's.
    #[test]
    fn a_drawing_nobody_waits_for_any_more_is_not_drawn() {
        let (release, held) = channel();
        hold(&LARGE, 1, held);
        let open = Arc::new(std::sync::atomic::AtomicBool::new(true));
        let (sent, received) = channel();
        let ask = |name: &'static str, bytes: &[u8], closes: bool| {
            let (sent, open) = (sent.clone(), open.clone());
            let wanted = move || !closes || open.load(Ordering::Acquire);
            decode(bytes.to_vec(), Bucket::FULL, wanted, move |result| {
                let _ = sent.send((name, result.is_ok()));
            });
        };
        let [its_own, shared] = ["#400", "#500"].map(large);
        ask("its own", &its_own, true);
        ask("shared", &shared, true);
        ask("shared, by another page", &shared, false);
        open.store(false, Ordering::Release);
        drop(release);
        let mut answers = [(); 3].map(|()| {
            received
                .recv_timeout(std::time::Duration::from_secs(10))
                .unwrap()
        });
        answers.sort();
        assert_eq!(
            answers,
            [
                ("its own", false),
                ("shared", false),
                ("shared, by another page", true)
            ]
        );
        assert_eq!([&its_own, &shared].map(|bytes| decodes_of(bytes)), [0, 1]);
    }

    fn bitmap(side: u16) -> Bitmap {
        Bitmap::from_pixels(Pixmap::new(side, side))
    }

    fn key(n: u8) -> Key {
        Key::of(&[n])
    }

    const B64: Bucket = Bucket {
        width: 64,
        height: 64,
    };

    #[test]
    fn the_least_recently_used_bitmap_is_evicted_first_within_one_budget() {
        // 16x16 = 1 KiB each; room for three.
        let mut cache = Cache::new(3 * 1024);
        cache.insert(key(1), bitmap(16));
        cache.insert(key(2), bitmap(16));
        cache.insert(key(3), bitmap(16));
        assert!(cache.get(key(1), B64).is_some());
        cache.insert(key(4), bitmap(16));
        assert!(cache.get(key(2), B64).is_none(), "oldest unused entry goes");
        for kept in [1, 3, 4] {
            assert!(cache.get(key(kept), B64).is_some());
        }
        assert_eq!(cache.bytes(), 3 * 1024);
        // Larger than the whole budget: served, never retained.
        cache.insert(key(5), bitmap(64));
        assert!(cache.get(key(5), B64).is_none());
        assert_eq!(cache.bytes(), 3 * 1024);
    }

    #[test]
    fn a_larger_decode_replaces_the_smaller_ones_it_serves() {
        let mut cache = Cache::new(1 << 20);
        let small = Bitmap::decode_to(&png(512, 256), B64).unwrap();
        let large = Bitmap::decode_to(&png(512, 256), Bucket::of(256., 256.)).unwrap();
        assert!(small.byte_len() < large.byte_len());
        cache.insert(key(1), small);
        assert!(
            cache.get(key(1), Bucket::of(256., 256.)).is_none(),
            "a small decode never upsamples"
        );
        cache.insert(key(1), large.clone());
        assert_eq!(cache.get(key(1), B64), Some(large));
        assert_eq!(cache.bytes(), 512 * 256 * 4);
    }

    #[test]
    fn decodes_cover_their_box_under_any_fit_and_never_exceed_the_source() {
        // A 2:1 source in a 64x64 box: cover needs 128x64.
        let wide = Bitmap::decode_to(&png(512, 256), B64).unwrap();
        assert_eq!((wide.pixels().width(), wide.pixels().height()), (128, 64));
        assert!(wide.serves(B64) && !wide.serves(Bucket::of(181., 64.)));
        // A wide box needs only its width from a wide source.
        let banner = Bitmap::decode_to(&png(512, 256), Bucket::of(256., 64.)).unwrap();
        assert_eq!(banner.pixels().width(), 256);
        let full = Bitmap::decode_to(&png(512, 256), Bucket::of(1024., 1024.)).unwrap();
        assert_eq!((full.pixels().width(), full.pixels().height()), (512, 256));
        assert!(full.serves(Bucket::FULL));
        assert_eq!(
            Bucket::of(0., 65.),
            Bucket {
                width: 64,
                height: 91
            }
        );
        assert_eq!(
            Bucket::of(1080., 9000.),
            Bucket {
                width: 1448,
                height: 4096
            }
        );
    }

    pub(crate) fn png(width: u32, height: u32) -> Vec<u8> {
        use ::image::ImageEncoder;
        let mut bytes = Vec::new();
        ::image::codecs::png::PngEncoder::new(&mut bytes)
            .write_image(
                &vec![200; (width * height * 4) as usize],
                width,
                height,
                ::image::ExtendedColorType::Rgba8,
            )
            .unwrap();
        bytes
    }
}
