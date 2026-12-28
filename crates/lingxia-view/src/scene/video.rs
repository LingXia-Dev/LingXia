//! `<video>` players as the View sees them: what a page asks of each player, what each reports,
//! and the host's resolution of an authored `src` to the URL a player opens.
use std::collections::HashMap;
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// Resolves an authored source under the page's authority; runs on the View worker.
pub type VideoResolver = Arc<dyn Fn(&str) -> Result<String, String> + Send + Sync>;

/// Past this many sources the cache starts over rather than grow with a feed.
const CACHED: usize = 256;

/// What a player opens with: `autoPlay` and `muted` count only then, as HTML's attributes do;
/// `looped` follows the prop. A quality switch hands the playing player's state to the next.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub paused: bool,
    pub muted: bool,
    pub looped: bool,
    pub rate: f32,
    pub volume: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            paused: false,
            muted: false,
            looped: false,
            rate: 1.0,
            volume: 1.0,
        }
    }
}

/// What a player plays: a page's `<video>` source, or a WebGPU canvas's frames.
#[derive(Clone, Debug, PartialEq)]
pub enum Media {
    Url(Source),
    /// The ring key of a WebGPU canvas. Only the scene builder makes one, for the canvas it
    /// lays out, so no source string a page writes can reach a canvas's frames.
    Canvas(String),
    /// An embedded `<webview>`'s captures, by its player key. Only the scene builder makes one, so
    /// no `<video src>` a page writes can play a web view.
    WebView(String),
}

/// One player's source and props, as the last scene built them.
#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    /// `(label, url)` per quality; a plain `src` is one variant labelled "".
    pub variants: Vec<(String, String)>,
    pub settings: Settings,
}

impl Source {
    /// The URL of `label`; "auto" or an unknown label plays the first variant.
    pub fn url(&self, label: Option<&str>) -> &str {
        label
            .and_then(|label| self.variants.iter().find(|(l, _)| l == label))
            .or(self.variants.first())
            .map_or("", |(_, url)| url)
    }

    /// Whether any variant of this source is a page-scoped pushed stream (`lx-stream://`).
    pub fn is_stream(&self) -> bool {
        self.variants
            .iter()
            .any(|(_, url)| url.starts_with("lx-stream://"))
    }

    /// The label "auto" plays in a box `height` device px tall: the shortest file at least that
    /// tall, else the tallest. `None` plays the first file: a label that is not a height
    /// ("720p", "720"), one file, a pushed stream, or no layout yet.
    pub fn auto_label(&self, height: f32) -> Option<&str> {
        if self.is_stream() {
            return None;
        }
        fn height_of(label: &str) -> Option<u32> {
            let digits = label.strip_suffix(['p', 'P']).unwrap_or(label);
            digits.parse().ok().filter(|h| *h > 0)
        }
        let heights = self
            .variants
            .iter()
            .map(|(label, _)| Some((height_of(label)?, label.as_str())))
            .collect::<Option<Vec<_>>>()?;
        if heights.len() < 2 || height.is_nan() || height < 1.0 {
            return None;
        }
        let height = height.round();
        heights
            .iter()
            .filter(|(h, _)| *h as f32 >= height)
            .min_by_key(|(h, _)| *h)
            .or_else(|| heights.iter().max_by_key(|(h, _)| *h))
            .map(|(_, label)| *label)
    }

    /// Whether "auto" picks among the files by the box's height.
    pub fn picks_by_box(&self) -> bool {
        self.auto_label(f32::MAX).is_some()
    }

    /// The labels a page can pick between; empty for a plain `src`.
    pub fn labels(&self) -> Vec<String> {
        self.variants
            .iter()
            .filter(|(label, _)| !label.is_empty())
            .map(|(label, _)| label.clone())
            .collect()
    }
}

/// The `{src, label}` list of a `sources` prop, already checked by the runtime.
pub fn variants(value: &serde_json::Value) -> Option<Vec<(String, String)>> {
    let list = value.as_array()?;
    if list.is_empty() || list.len() > 8 {
        return None;
    }
    let out: Vec<(String, String)> = list
        .iter()
        .map(|entry| {
            let src = entry["src"]
                .as_str()
                .filter(|s| !s.is_empty() && !s.contains('\0'))?;
            let label = entry["label"]
                .as_str()
                .filter(|l| !l.is_empty() && l.chars().count() <= 32 && *l != "auto")?;
            Some((label.to_owned(), src.to_owned()))
        })
        .collect::<Option<_>>()?;
    let unique = out
        .iter()
        .enumerate()
        .all(|(i, (label, _))| out[..i].iter().all(|(l, _)| l != label));
    unique.then_some(out)
}

/// An imperative edge from a handle or Logic: it never changes the props' values.
#[derive(Clone, Debug, PartialEq)]
pub enum VideoOp {
    Play,
    Pause,
    Seek(f64),
    SetMuted(bool),
    SetVolume(f32),
    SetRate(f32),
    /// A label of `sources` or of an adaptive stream's renditions; `None` is "auto".
    SetQuality(Option<String>),
    Retry,
}

impl VideoOp {
    /// The runtime's `(op, value)` form.
    pub fn parse(op: &str, value: f64, text: &str) -> Option<Self> {
        Some(match op {
            "play" => Self::Play,
            "pause" => Self::Pause,
            "seek" if value.is_finite() && value >= 0.0 => Self::Seek(value),
            "muted" => Self::SetMuted(value != 0.0),
            "volume" if (0.0..=1.0).contains(&value) => Self::SetVolume(value as f32),
            "rate" if (0.25..=4.0).contains(&value) => Self::SetRate(value as f32),
            "retry" => Self::Retry,
            "quality" if text == "auto" => Self::SetQuality(None),
            "quality" if !text.is_empty() => Self::SetQuality(Some(text.to_owned())),
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct VideoError {
    pub code: &'static str,
    pub message: String,
    pub recoverable: bool,
}

impl VideoError {
    /// What every platform answers to a seek the video cannot take.
    pub fn no_seek() -> Self {
        Self::new("VIDEO_NO_SEEK", "this video cannot seek")
    }

    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: format!("{code}: {}", message.into()),
            recoverable: matches!(code, "VIDEO_NETWORK" | "VIDEO_BUSY"),
        }
    }

    pub fn with_recoverable(
        code: &'static str,
        message: impl Into<String>,
        recoverable: bool,
    ) -> Self {
        let message = message.into();
        let formatted = if message.starts_with(code) {
            message
        } else {
            format!("{code}: {message}")
        };
        Self {
            code,
            message: formatted,
            recoverable,
        }
    }

    /// A host resolver's message names its code first; others are source errors.
    pub fn from_message(message: &str) -> Self {
        const CODES: [&str; 11] = [
            "VIDEO_SOURCE",
            "VIDEO_NOT_GRANTED",
            "VIDEO_NETWORK",
            "VIDEO_NOT_FOUND",
            "VIDEO_FORMAT",
            "VIDEO_DECODE",
            "VIDEO_DECODERS",
            "VIDEO_BUSY",
            "VIDEO_NO_PLAYER",
            "VIDEO_NO_SEEK",
            "VIDEO_UNSUPPORTED",
        ];
        let code = CODES
            .into_iter()
            .find(|code| message.contains(code))
            .unwrap_or("VIDEO_SOURCE");
        let recoverable_tag = format!("{code}(recoverable)");
        let recoverable =
            matches!(code, "VIDEO_NETWORK" | "VIDEO_BUSY") || message.contains(&recoverable_tag);
        let cleaned = if message.contains(&recoverable_tag) {
            message.replace(&recoverable_tag, code)
        } else {
            message.to_owned()
        };
        Self {
            code,
            message: cleaned
                .find(code)
                .map_or(cleaned.as_str(), |at| &cleaned[at..])
                .to_owned(),
            recoverable,
        }
    }
}

/// Counted, not compared by state: a short seek begins and ends between two reports.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Seeks {
    pub asked: u64,
    pub finished: u64,
    /// A replay can leave the player playing on both sides of a report.
    pub(crate) replays: u64,
    /// Where the last of them landed, in seconds, the newest at the end.
    places: Vec<f64>,
}

impl Seeks {
    /// Far more seeks than end between two reports.
    const KEPT: usize = 64;

    pub fn finish(&mut self, at: f64) {
        self.finished += 1;
        if self.places.len() == Self::KEPT {
            self.places.remove(0);
        }
        self.places.push(at);
    }

    /// Where the seeks finished since `before` landed, in their order.
    pub fn since(&self, before: &Self) -> &[f64] {
        // A player opened again counts from zero.
        let new = self.finished.checked_sub(before.finished);
        let new = new.unwrap_or(self.finished) as usize;
        &self.places[self.places.len().saturating_sub(new)..]
    }
}

/// The targets of the seeks in flight, for a player that reports each landing with its place and
/// may leave out those a later one overtook.
#[derive(Debug, Default)]
pub struct Landings(Mutex<Vec<f64>>);

impl Landings {
    fn held(&self) -> std::sync::MutexGuard<'_, Vec<f64>> {
        self.0.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// A seek to `target` starts; past the end of the clip it lands there.
    pub fn ask(&self, target: f64, duration: Option<f64>) {
        let end = duration.filter(|end| *end > 0.0).unwrap_or(f64::INFINITY);
        self.held().push(target.min(end));
    }

    /// A seek landed at `at`: the one that went nearest there, and with it those before it.
    pub fn land(&self, at: f64) {
        let mut held = self.held();
        let mut landed = (0, f64::INFINITY);
        for (index, target) in held.iter().enumerate() {
            let off = (target - at).abs();
            if off <= landed.1 {
                landed = (index + 1, off);
            }
        }
        held.drain(..landed.0);
    }

    /// The player refused the seek asked last.
    pub fn refuse(&self) {
        self.held().pop();
    }

    /// Where the last seek goes, until it lands.
    pub fn target(&self) -> Option<f64> {
        self.held().last().copied()
    }

    pub fn clear(&self) {
        self.held().clear();
    }
}

/// A player's state, as `useVideo` reads it and events derive from it.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub load_state: &'static str,
    pub current_time: f64,
    /// Positive infinity for live playback, `None` while unknown.
    pub duration: Option<f64>,
    /// The registry keeps the last known value through a quality switch.
    pub live: bool,
    pub paused: bool,
    pub ended: bool,
    pub buffering: bool,
    /// From an accepted [`VideoOp::Seek`] until it ends. The registry shows only what the page
    /// asked for, so a player may report its own seeks and waits here too.
    pub seeking: bool,
    #[serde(skip)]
    pub seeks: Seeks,
    /// False for a video that plays but can only go on, as a live stream without a window; `None`
    /// while a player does not know. The registry fills in its last answer.
    #[serde(rename = "canSeek")]
    pub seekable: Option<bool>,
    /// Seconds ready past `current_time`.
    pub buffered_ahead: f64,
    pub video_width: u32,
    pub video_height: u32,
    pub playback_rate: f32,
    pub volume: f32,
    pub muted: bool,
    /// "auto" or the label now on screen; `qualities` are the labels to pick between.
    pub quality: String,
    pub qualities: Vec<String>,
    /// The label on screen, which "auto" leaves to the player.
    #[serde(skip)]
    pub shown: String,
    pub error: Option<VideoError>,
    /// Paused because no frame draws it; plays again once one does.
    #[serde(skip)]
    pub parked: bool,
}

impl Default for Status {
    fn default() -> Self {
        Self {
            load_state: "empty",
            current_time: 0.0,
            duration: None,
            live: false,
            paused: true,
            ended: false,
            buffering: false,
            seeking: false,
            seeks: Seeks::default(),
            seekable: None,
            buffered_ahead: 0.0,
            video_width: 0,
            video_height: 0,
            playback_rate: 1.0,
            volume: 1.0,
            muted: false,
            quality: "auto".into(),
            qualities: Vec::new(),
            shown: String::new(),
            error: None,
            parked: false,
        }
    }
}

/// Where a player is, in ms, for a player that reopens or seeks asynchronously: before it is
/// prepared, the seek parked for its prepare (`-1` none); while a seek is in flight, that seek's
/// target, since the player's clock still reads the old place; otherwise its clock.
pub fn resume_ms(prepared: bool, seeking: bool, target: i64, parked: i64, current: i64) -> i64 {
    if !prepared {
        parked.max(0)
    } else if seeking && target >= 0 {
        target
    } else {
        current.max(0)
    }
}

/// Upscale nobody sees: a 1080-row rendition fills a 1084-px box rather than fetching 1440p.
const UPSCALE_SLACK: f32 = 1.05;

/// The rendition "auto" may climb to for a picture of `px` device pixels drawn with `fit`: the
/// smallest of `renditions` (width, height) that draws without visible upscaling, so auto never
/// fetches more pixels than the picture shows. `None` leaves auto uncapped: no layout yet, or no
/// rendition is that large.
pub fn auto_cap(
    px: [f32; 2],
    fit: crate::scene::image::Fit,
    renditions: &[[f32; 2]],
) -> Option<usize> {
    use crate::scene::image::Fit;
    let px = px.map(f32::round);
    if !(px[0] >= 1.0 && px[1] >= 1.0) {
        return None;
    }
    let draws_unscaled = |r: &[f32; 2]| {
        let (sx, sy) = (px[0] / r[0], px[1] / r[1]);
        r[0] > 0.0
            && r[1] > 0.0
            && match fit {
                Fit::Contain => sx.min(sy) <= UPSCALE_SLACK,
                Fit::Cover => sx.max(sy) <= UPSCALE_SLACK,
                Fit::Fill | Fit::Natural | Fit::Pixels(_) => {
                    sx <= UPSCALE_SLACK && sy <= UPSCALE_SLACK
                }
            }
    };
    renditions
        .iter()
        .enumerate()
        .filter(|(_, r)| draws_unscaled(r))
        .min_by(|(_, a), (_, b)| (a[0] * a[1]).total_cmp(&(b[0] * b[1])))
        .map(|(index, _)| index)
}

/// The window orientation a full-screen video asks for: the shape of its picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Orientation {
    Landscape,
    Portrait,
}

impl Orientation {
    fn code(orientation: Option<Self>) -> u8 {
        match orientation {
            None => 0,
            Some(Self::Landscape) => 1,
            Some(Self::Portrait) => 2,
        }
    }

    fn from_code(code: u8) -> Option<Self> {
        match code {
            1 => Some(Self::Landscape),
            2 => Some(Self::Portrait),
            _ => None,
        }
    }
}

/// What the full-screen layer asks of the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Presentation {
    Inline,
    /// Full screen, the window locked to the picture's shape, or left free for a square one.
    Fullscreen(Option<Orientation>),
}

impl Presentation {
    // 0 inline, 1 and 2 an orientation, 3 full screen with none.
    fn code(self) -> u8 {
        match self {
            Self::Inline => 0,
            Self::Fullscreen(None) => 3,
            Self::Fullscreen(orientation) => Orientation::code(orientation),
        }
    }

    pub(crate) fn parse(text: &str) -> Option<Self> {
        match text {
            "" => Some(Self::Inline),
            "free" => Some(Self::Fullscreen(None)),
            "landscape" => Some(Self::Fullscreen(Some(Orientation::Landscape))),
            "portrait" => Some(Self::Fullscreen(Some(Orientation::Portrait))),
            _ => None,
        }
    }
}

static SCOPES: AtomicU64 = AtomicU64::new(1);

/// A page's players: their keys are scoped to it, and their sources resolved under its authority.
pub(crate) struct Sources {
    scope: u64,
    resolver: Option<VideoResolver>,
    resolved: HashMap<String, Result<String, VideoError>>,
    /// Written by the runtime's full-screen layer as a [`Presentation`] code, read into each
    /// frame's metrics.
    orientation: Arc<AtomicU8>,
}

impl Default for Sources {
    fn default() -> Self {
        Self {
            scope: SCOPES.fetch_add(1, Ordering::Relaxed),
            resolver: None,
            resolved: HashMap::new(),
            orientation: Arc::default(),
        }
    }
}

impl Sources {
    pub(crate) fn has_resolver(&self) -> bool {
        self.resolver.is_some()
    }

    pub(crate) fn set_resolver(&mut self, resolver: VideoResolver) {
        self.resolver = Some(resolver);
        self.resolved.clear();
    }

    pub(crate) fn scope(&self) -> u64 {
        self.scope
    }

    pub(crate) fn orientation(&self) -> Option<Orientation> {
        Orientation::from_code(self.orientation.load(Ordering::Relaxed))
    }

    /// Whether a player is shown full screen.
    pub(crate) fn fullscreen(&self) -> bool {
        self.orientation.load(Ordering::Relaxed) != 0
    }

    /// Sets what [`Self::orientation`] and [`Self::fullscreen`] read; the runtime's global holds one.
    pub(crate) fn presentation_writer(&self) -> impl Fn(Presentation) + 'static {
        let cell = self.orientation.clone();
        move |presentation| cell.store(presentation.code(), Ordering::Relaxed)
    }

    /// The renderer's key for the page's player named `player` (`name:…` or `el:…`).
    pub(crate) fn key(&self, player: &str) -> String {
        key(self.scope, player)
    }

    /// The player URL for `src`; without a host resolver the source is the URL.
    pub(crate) fn url(&mut self, src: &str) -> Result<String, VideoError> {
        if let Some(url) = self.resolved.get(src) {
            return url.clone();
        }
        let url = match &self.resolver {
            None => Ok(src.to_owned()),
            Some(resolve) => resolve(src).map_err(|error| {
                let failure = VideoError::from_message(&error);
                log::warn!(target: "lingxia_view", "{}", refusal_line(src, &error, &failure));
                failure
            }),
        };
        if self.resolved.len() >= CACHED {
            self.resolved.clear();
        }
        self.resolved.insert(src.to_owned(), url.clone());
        url
    }
}

impl Drop for Sources {
    fn drop(&mut self) {
        crate::renderer::video_forget(self.scope);
    }
}

/// Names a source among the app's own files. Any other address may carry a token, and the error
/// may repeat it.
fn refusal_line(src: &str, error: &str, failure: &VideoError) -> String {
    match src.split_once(':') {
        Some((scheme, _)) if !scheme.eq_ignore_ascii_case("lx") => {
            format!("<video>: a source was refused, {}", failure.code)
        }
        _ => format!("<video src=\"{src}\">: {error}"),
    }
}

pub(crate) fn key(scope: u64, player: &str) -> String {
    format!("{scope}/{player}")
}

#[cfg(test)]
mod auto_cap_tests {
    use super::auto_cap;
    use crate::scene::image::Fit;

    /// vodobox's ladder, highest first: 2160p down to 144p.
    const LADDER: [[f32; 2]; 8] = [
        [3840.0, 2160.0],
        [2560.0, 1440.0],
        [1920.0, 1080.0],
        [1280.0, 720.0],
        [854.0, 480.0],
        [640.0, 360.0],
        [426.0, 240.0],
        [256.0, 144.0],
    ];

    fn label(px: [f32; 2], fit: Fit) -> Option<f32> {
        auto_cap(px, fit, &LADDER).map(|i| LADDER[i][1])
    }

    #[test]
    fn a_portrait_phone_inline_player_stops_at_the_first_rendition_its_box_does_not_upscale() {
        // 390 pt wide 16:9 box at 3x: 1170 x 658 px.
        assert_eq!(label([390.0 * 3.0, 219.4 * 3.0], Fit::Contain), Some(720.0));
        // The same box at 2x: 780 x 439 px.
        assert_eq!(label([780.0, 438.8], Fit::Contain), Some(480.0));
    }

    #[test]
    fn full_screen_on_a_landscape_phone_climbs_to_the_screen() {
        // 2400 x 1080 px screen, letterboxed 16:9 picture.
        assert_eq!(label([2400.0, 1080.0], Fit::Contain), Some(1080.0));
        // Cover fills the wider screen: 1920 x 1080 would stretch past its width.
        assert_eq!(label([2400.0, 1080.0], Fit::Cover), Some(1440.0));
    }

    #[test]
    fn a_few_pixels_short_still_counts_as_filled() {
        // A 1084 x 2412 phone in landscape: 1080 rows upscale 0.4%, not worth 1.8x the pixels.
        assert_eq!(label([2412.0, 1084.0], Fit::Contain), Some(1080.0));
        // 1242 rows are 15% short of 1080: the next rung up.
        assert_eq!(label([2208.0, 1242.0], Fit::Contain), Some(1440.0));
        // Exact fits are unchanged.
        assert_eq!(label([1920.0, 1080.0], Fit::Contain), Some(1080.0));
        assert_eq!(label([1280.0, 720.0], Fit::Cover), Some(720.0));
    }

    #[test]
    fn auto_takes_the_smallest_rendition_that_covers_the_box_never_one_below_it() {
        let ladder = [[640.0, 360.0], [1280.0, 720.0], [1920.0, 1080.0]];
        let pick = |px: [f32; 2]| auto_cap(px, Fit::Contain, &ladder).map(|i| ladder[i][1]);
        // The Pixel's inline box: 360p would upscale 1.55x.
        assert_eq!(pick([993.0, 558.0]), Some(720.0));
        assert_eq!(pick([640.0, 360.0]), Some(360.0));
        // 1.6% past 720p is within the slack nobody sees; 6% past it climbs.
        assert_eq!(pick([1300.0, 731.0]), Some(720.0));
        assert_eq!(pick([1360.0, 765.0]), Some(1080.0));
    }

    #[test]
    fn a_box_larger_than_every_rendition_leaves_auto_uncapped() {
        assert_eq!(label([5120.0, 2880.0], Fit::Contain), None);
    }

    #[test]
    fn no_layout_yet_is_no_cap_yet() {
        assert_eq!(label([0.0, 0.0], Fit::Contain), None);
        assert_eq!(label([1170.0, 0.0], Fit::Contain), None);
        assert_eq!(label([f32::NAN, 600.0], Fit::Contain), None);
    }

    #[test]
    fn subpixel_layout_does_not_skip_a_rung() {
        assert_eq!(label([1920.3, 1080.2], Fit::Fill), Some(1080.0));
    }
}

#[cfg(test)]
mod tests {
    use super::{Landings, Seeks, VideoError, refusal_line, resume_ms};

    #[test]
    fn a_landing_ends_its_own_seek_and_those_before_it() {
        let landings = Landings::default();
        landings.land(0.0);
        assert_eq!(landings.target(), None, "a landing nobody asked for");
        for (targets, lands, left) in [
            (vec![10.0, 20.0, 30.0], 10.0, Some(30.0)),
            (vec![10.0, 20.0, 30.0], 30.04, None),
            // One step of a scrubber apart.
            (vec![10.0, 10.1], 10.0, Some(10.1)),
            // Past the end of a clip of 60 s, the first left out.
            (vec![50.0, 65.0], 60.0, None),
        ] {
            landings.clear();
            for target in &targets {
                landings.ask(*target, Some(60.0));
            }
            landings.land(lands);
            assert_eq!(landings.target(), left, "{targets:?} at {lands}");
        }
        landings.clear();
        landings.ask(1e6, None);
        landings.land(6.0);
        assert_eq!(landings.target(), None, "a clip whose length is not known");
        landings.ask(1.0, None);
        landings.ask(2.0, None);
        landings.refuse();
        assert_eq!(landings.target(), Some(1.0));
    }

    #[test]
    fn a_report_tells_only_the_seeks_since_the_one_before() {
        let mut seeks = Seeks::default();
        seeks.finish(1.0);
        let before = seeks.clone();
        assert_eq!(seeks.since(&before), [0.0; 0]);
        seeks.finish(2.0);
        seeks.finish(3.0);
        assert_eq!(seeks.since(&before), [2.0, 3.0]);
        let mut again = Seeks::default();
        again.finish(4.0);
        assert_eq!(again.since(&seeks), [4.0], "a player opened again");
    }

    #[test]
    fn a_refused_web_video_is_logged_without_its_address() {
        let line = |src: &str| {
            let error = format!("VIDEO_NOT_GRANTED: {src}");
            refusal_line(src, &error, &VideoError::from_message(&error))
        };
        let web = line("https://media.example/film.mp4?token=secret");
        assert!(web.contains("VIDEO_NOT_GRANTED"));
        assert!(!web.contains("media.example") && !web.contains("secret"));
        assert!(line("assets/intro.mp4").contains("assets/intro.mp4"));
    }

    #[test]
    fn a_pin_parked_behind_a_reopen_resumes_at_the_restore_seek() {
        // 480p pinned at 3.7 s: its reopen parks the position until prepared.
        assert_eq!(resume_ms(false, false, -1, 3711, 0), 3711);
        // 480p prepared: the restore seek is in flight and the clock still reads 0. The 288p pin
        // parked meanwhile reopens now, from the seek's target, not from 0.
        assert_eq!(resume_ms(true, true, 3711, -1, 0), 3711);
        // The seek landed: the clock is right again.
        assert_eq!(resume_ms(true, false, -1, -1, 3790), 3790);
    }

    #[test]
    fn a_fresh_player_starts_at_zero() {
        assert_eq!(resume_ms(false, false, -1, -1, 0), 0);
        assert_eq!(resume_ms(true, true, -1, -1, 1200), 1200);
    }
}

#[cfg(test)]
mod auto_label_tests {
    use super::{Settings, Source};

    fn files(labels: &[&str]) -> Source {
        Source {
            variants: labels
                .iter()
                .map(|l| (l.to_string(), format!("{l}.mp4")))
                .collect(),
            settings: Settings::default(),
        }
    }

    #[test]
    fn auto_takes_the_shortest_file_that_fills_the_box() {
        let source = files(&["360p", "720p", "1080p"]);
        assert_eq!(source.auto_label(558.0), Some("720p"));
        assert_eq!(source.auto_label(720.0), Some("720p"));
        assert_eq!(source.auto_label(200.0), Some("360p"));
    }

    #[test]
    fn auto_takes_the_tallest_file_when_none_fills_the_box() {
        assert_eq!(files(&["360p", "720"]).auto_label(1600.0), Some("720"));
    }

    #[test]
    fn auto_keeps_the_first_file_without_heights_or_layout() {
        assert_eq!(files(&["360p", "HD"]).auto_label(558.0), None);
        assert_eq!(files(&["720p"]).auto_label(558.0), None);
        assert_eq!(files(&["360p", "720p"]).auto_label(0.0), None);
    }
}
