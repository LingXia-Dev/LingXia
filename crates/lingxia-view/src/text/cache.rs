use parley::{Alignment, AlignmentOptions, Layout};
use std::collections::HashMap;
use std::sync::Arc;

type TextLayout = Layout<crate::text::RunBrush>;
/// A text's family, slant and stretch (tenths of a percent).
pub(crate) type Face = (crate::text::style::Family, crate::text::style::Slant, u16);

/// Room for a full page's texts and the next frame's changes; past `NODES` entries, or half the
/// text bytes, a new frame keeps only what the last one used.
const MAX_ENTRIES: usize = 2 * crate::protocol::limits::NODES;
const MAX_TEXT_BYTES: usize = 2 * 1024 * 1024;
const MAX_ENTRY_BYTES: usize = 16 * 1024;
/// Broken layouts and ellipsis cuts: a few widths per text, trimmed the same way.
const MAX_BROKEN: usize = 4 * crate::protocol::limits::NODES;

#[derive(Clone, PartialEq, Eq, Hash)]
pub(crate) struct Key {
    text: String,
    size: u32,
    letter_spacing: u32,
    weight: u32,
    line_height: Option<u32>,
    face: Face,
    word_break: u8,
    overflow_wrap: u8,
    nowrap: bool,
    features: String,
    rtl: bool,
    /// Rich text: a hash of its run ranges and the run styles shaping reads; 0 for plain text.
    runs: u64,
}
impl Key {
    /// Everything shaping reads, for any text.
    pub(crate) fn shaping(
        text: &str,
        size_and_spacing: (f32, f32),
        weight: f32,
        line_height: Option<f32>,
        face: Face,
        (word_break, overflow_wrap, nowrap, features): (u8, u8, bool, &str),
        rtl: bool,
    ) -> Self {
        Self {
            text: text.into(),
            size: size_and_spacing.0.to_bits(),
            letter_spacing: size_and_spacing.1.to_bits(),
            weight: weight.to_bits(),
            line_height: line_height.map(f32::to_bits),
            face,
            word_break,
            overflow_wrap,
            nowrap,
            features: features.into(),
            rtl,
            runs: 0,
        }
    }

    pub(crate) fn cacheable(&self) -> bool {
        self.text.len() <= MAX_ENTRY_BYTES
    }

    pub(crate) fn with_runs(mut self, runs: u64) -> Self {
        self.runs = runs;
        self
    }
}

/// How a layout's lines are broken: the width (bits, `u32::MAX` unbounded) and the alignment
/// applied after (`u8::MAX` none).
pub(crate) type Lines = (u32, u8);

fn lines_of(width: Option<f32>, align: Option<Alignment>) -> Lines {
    (
        width.map_or(u32::MAX, f32::to_bits),
        align.map_or(u8::MAX, |align| align as u8),
    )
}

/// Each email address's start, `@` and end (bytes).
pub(crate) type AddressSpans = Vec<(usize, usize, usize)>;

/// The layout with an address's breaks open, and the addresses in it.
type Fallback = Arc<(TextLayout, AddressSpans)>;

/// A shaped text, shared with the cache until a caller changes it.
#[derive(Clone)]
pub(crate) struct ShapedText {
    layout: Arc<TextLayout>,
    /// For text holding an email address: the layout as shaped, each address whole, and the same
    /// text with the address's breaks open, both unbroken; the second is used at a width where an
    /// address does not fit a line of the first.
    fallback: Option<(Arc<TextLayout>, Fallback)>,
    /// The cache entry it was shaped as; its line breaks are cached under it.
    shape: Option<u64>,
    lines: Option<Lines>,
    /// A hash of every shaping input: equal values measure the same, cached or not.
    measure: Option<u64>,
}

impl std::ops::Deref for ShapedText {
    type Target = TextLayout;
    fn deref(&self) -> &TextLayout {
        &self.layout
    }
}

impl ShapedText {
    pub(crate) fn owned(layout: TextLayout, fallback: Option<(TextLayout, AddressSpans)>) -> Self {
        let layout = Arc::new(layout);
        Self {
            fallback: fallback.map(|fallback| (layout.clone(), Arc::new(fallback))),
            layout,
            shape: None,
            lines: None,
            measure: None,
        }
    }

    /// The cache entry this text was shaped as.
    pub(crate) fn shape_id(&self) -> Option<u64> {
        self.shape
    }

    /// What its measured size depends on; it survives eviction, so a reshape relays out nothing.
    pub(crate) fn measure_key(&self) -> Option<u64> {
        self.measure
    }

    pub(crate) fn with_measure(mut self, measure: u64) -> Self {
        self.measure = Some(measure);
        self
    }

    /// The cached entry and line breaks this text is laid out as; equal ids lay out the same.
    pub(crate) fn broken_id(&self) -> Option<(u64, Lines)> {
        self.shape.zip(self.lines)
    }

    /// The laid-out paragraph itself, shared rather than copied.
    pub(crate) fn shared(&self) -> Arc<TextLayout> {
        self.layout.clone()
    }

    pub(crate) fn into_layout(self) -> TextLayout {
        Arc::unwrap_or_clone(self.layout)
    }
}

struct Entry {
    layout: Arc<TextLayout>,
    fallback: Option<Fallback>,
    id: u64,
    used: u64,
}

/// Shaped layouts by everything that changes glyphs, and their line breaks by width and
/// alignment, so an unchanged text costs neither shaping nor breaking on later frames.
#[derive(Default)]
pub(crate) struct TextCache {
    entries: HashMap<Key, Entry>,
    /// Each broken layout and the frame that last used it.
    broken: HashMap<(u64, Lines), (Arc<TextLayout>, u64)>,
    /// Ellipsis cuts by the whole text's entry, width and line limit; `None` when it fits.
    cuts: HashMap<CutKey, (Option<ShapedText>, u64)>,
    text_bytes: usize,
    next: u64,
    /// The layout pass in progress; entries carry the last one that used them.
    frame: u64,
    /// Texts shaped, cached or not.
    #[cfg(test)]
    pub(crate) shaped: usize,
}

type CutKey = (u64, u32, Option<usize>, bool);

impl TextCache {
    /// Starts a layout pass. Past the soft bounds, keeps only what the last pass used, in one
    /// sweep, so eviction costs nothing per insert and never drops a text the page still shows.
    pub(crate) fn begin_frame(&mut self) {
        let last = self.frame;
        let mut pruned_entries = false;
        if self.entries.len() > MAX_ENTRIES / 2 || self.text_bytes > MAX_TEXT_BYTES / 2 {
            let mut freed = 0;
            self.entries.retain(|key, entry| {
                let keep = entry.used == last;
                if !keep {
                    freed += key.text.len();
                }
                keep
            });
            self.text_bytes -= freed;
            pruned_entries = true;
        }
        if pruned_entries || self.broken.len() > MAX_BROKEN / 2 {
            self.broken.retain(|_, (_, used)| *used == last);
        }
        if pruned_entries || self.cuts.len() > MAX_BROKEN / 2 {
            self.cuts.retain(|_, (_, used)| *used == last);
        }
        self.frame += 1;
    }

    pub(crate) fn get(&mut self, key: &Key) -> Option<ShapedText> {
        let entry = self.entries.get_mut(key)?;
        entry.used = self.frame;
        Some(ShapedText {
            layout: entry.layout.clone(),
            fallback: entry
                .fallback
                .clone()
                .map(|fallback| (entry.layout.clone(), fallback)),
            shape: Some(entry.id),
            lines: Some(lines_of(None, None)),
            measure: None,
        })
    }

    /// Cache `layout`, unbroken lines (`break_all_lines(None)`) already applied. Past the hard
    /// bounds within one pass the text is returned uncached.
    pub(crate) fn insert(
        &mut self,
        key: Key,
        layout: TextLayout,
        fallback: Option<(TextLayout, AddressSpans)>,
    ) -> ShapedText {
        if self.entries.len() >= MAX_ENTRIES || self.text_bytes + key.text.len() > MAX_TEXT_BYTES {
            return ShapedText::owned(layout, fallback);
        }
        self.next += 1;
        let layout = Arc::new(layout);
        let fallback = fallback.map(Arc::new);
        self.text_bytes += key.text.len();
        self.entries.insert(
            key,
            Entry {
                layout: layout.clone(),
                fallback: fallback.clone(),
                id: self.next,
                used: self.frame,
            },
        );
        ShapedText {
            fallback: fallback.map(|fallback| (layout.clone(), fallback)),
            layout,
            shape: Some(self.next),
            lines: Some(lines_of(None, None)),
            measure: None,
        }
    }

    /// Break `text` at `width` and apply `align`, reusing an earlier frame's result.
    pub(crate) fn break_lines(
        &mut self,
        text: &mut ShapedText,
        width: Option<f32>,
        align: Option<Alignment>,
    ) {
        let lines = lines_of(width, align);
        if text.lines == Some(lines) {
            return;
        }
        text.lines = Some(lines);
        if let Some(id) = text.shape
            && let Some((hit, used)) = self.broken.get_mut(&(id, lines))
        {
            *used = self.frame;
            text.layout = hit.clone();
            return;
        }
        if let Some((shaped, fallback)) = &text.fallback {
            // Both start from their shaped layouts, so the choice depends on the width alone
            // and a box animating its width never flips between them.
            let mut layout = Arc::unwrap_or_clone(shaped.clone());
            layout.break_all_lines(width);
            if let Some(width) = width
                && (overflows(&layout, width) || splits_address(&layout, &fallback.1))
            {
                layout = fallback.0.clone();
                break_at_addresses(&mut layout, width, &fallback.1);
            }
            text.layout = Arc::new(layout);
        } else {
            Arc::make_mut(&mut text.layout).break_all_lines(width);
        }
        if let Some(align) = align {
            Arc::make_mut(&mut text.layout).align(align, AlignmentOptions::default());
        }
        if let Some(id) = text.shape
            && self.broken.len() < MAX_BROKEN
        {
            self.broken
                .insert((id, lines), (text.layout.clone(), self.frame));
        }
    }

    /// The ellipsis cut of the text shaped as `shape`, if one was made at this width.
    pub(crate) fn cut(
        &mut self,
        key: (u64, f32, Option<usize>, bool),
    ) -> Option<Option<ShapedText>> {
        let (cut, used) = self.cuts.get_mut(&(key.0, key.1.to_bits(), key.2, key.3))?;
        *used = self.frame;
        Some(cut.clone())
    }

    pub(crate) fn keep_cut(
        &mut self,
        key: (u64, f32, Option<usize>, bool),
        cut: Option<ShapedText>,
    ) {
        if self.cuts.len() < MAX_BROKEN {
            self.cuts
                .insert((key.0, key.1.to_bits(), key.2, key.3), (cut, self.frame));
        }
    }

    pub(crate) fn clear(&mut self) {
        self.entries.clear();
        self.broken.clear();
        self.cuts.clear();
        self.text_bytes = 0;
    }
}

/// Whether a line's content, hanging whitespace aside, is wider than `width`.
fn overflows(layout: &TextLayout, width: f32) -> bool {
    layout.lines().any(|line| {
        let metrics = line.metrics();
        metrics.advance - metrics.hanging_advance > width + 0.01
    })
}

/// Whether a line starts inside an address: `overflow-wrap` cut it, as it does not fit a line whole.
fn splits_address(layout: &TextLayout, spans: &[(usize, usize, usize)]) -> bool {
    layout.lines().skip(1).any(|line| {
        let start = line.text_range().start;
        spans
            .iter()
            .any(|&(from, _, end)| from < start && start < end)
    })
}

/// Breaks `layout` at `width`, but where an address's domain would run on past a line that also
/// holds its local part, ends that line before the `@` instead: each part stays whole as long as
/// it fits alone.
fn break_at_addresses(layout: &mut TextLayout, width: f32, spans: &[(usize, usize, usize)]) {
    let mut caps: Vec<(usize, f32)> = Vec::new();
    for _ in 0..=spans.len() {
        let mut breaker = layout.break_lines();
        breaker.state_mut().set_layout_max_advance(width);
        let mut line = 0;
        loop {
            let cap = caps
                .iter()
                .find(|(at, _)| *at == line)
                .map_or(width, |(_, cap)| *cap);
            breaker.state_mut().set_line_max_advance(cap);
            match breaker.break_next() {
                None => break,
                Some(parley::YieldData::InlineBoxBreak(_)) => {
                    let x = breaker.state().line_x();
                    breaker.state_mut().append_inline_box_to_line(x, 0.0, 0.0);
                }
                Some(_) => line += 1,
            }
        }
        breaker.finish();
        match split_address(layout, spans) {
            Some((line, cap)) if !caps.iter().any(|(at, _)| *at == line) => caps.push((line, cap)),
            _ => return,
        }
    }
}

/// The first line holding an address's local part and `@` whose domain goes on to the next
/// line, and the advance from that line's start to the `@`.
fn split_address(layout: &TextLayout, spans: &[(usize, usize, usize)]) -> Option<(usize, f32)> {
    for (index, line) in layout.lines().enumerate() {
        let range = line.text_range();
        for &(_, at, end) in spans {
            if at > range.start && at < range.end && range.end < end {
                let mut advance = 0.0;
                let mut cluster = parley::Cluster::from_byte_index(layout, range.start)?;
                while cluster.text_range().start < at {
                    advance += cluster.advance();
                    cluster = cluster.next_logical()?;
                }
                return Some((index, advance + 0.01));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cache_keys_include_all_shape_styles_and_bound_retention() {
        let key = |text: &str| {
            Key::shaping(
                text,
                (16.0, 0.0),
                400.0,
                None,
                (
                    crate::text::style::Family::Sans,
                    crate::text::style::Slant::Normal,
                    1000,
                ),
                (0, 0, false, ""),
                false,
            )
        };
        let mut cache = TextCache::default();
        let layout = Layout::default();
        let layout = || layout.clone();
        cache.insert(key("label"), layout(), None);
        assert!(cache.get(&key("label")).is_some());
        for changed in [
            Key::shaping(
                "label",
                (16.0, 2.0),
                400.0,
                None,
                (
                    crate::text::style::Family::Sans,
                    crate::text::style::Slant::Normal,
                    1000,
                ),
                (0, 0, false, ""),
                false,
            ),
            Key::shaping(
                "label",
                (16.0, 0.0),
                400.0,
                None,
                (
                    crate::text::style::Family::Sans,
                    crate::text::style::Slant::Italic,
                    1000,
                ),
                (0, 0, false, ""),
                false,
            ),
            Key::shaping(
                "label",
                (17.0, 0.0),
                400.0,
                None,
                (
                    crate::text::style::Family::Sans,
                    crate::text::style::Slant::Normal,
                    1000,
                ),
                (0, 0, false, ""),
                false,
            ),
            Key::shaping(
                "label",
                (16.0, 0.0),
                600.0,
                None,
                (
                    crate::text::style::Family::Sans,
                    crate::text::style::Slant::Normal,
                    1000,
                ),
                (0, 0, false, ""),
                false,
            ),
            Key::shaping(
                "label",
                (16.0, 0.0),
                400.0,
                Some(24.0),
                (
                    crate::text::style::Family::Sans,
                    crate::text::style::Slant::Normal,
                    1000,
                ),
                (0, 0, false, ""),
                false,
            ),
            Key::shaping(
                "label",
                (16.0, 0.0),
                400.0,
                None,
                (
                    crate::text::style::Family::Mono,
                    crate::text::style::Slant::Normal,
                    1000,
                ),
                (0, 0, false, ""),
                false,
            ),
            Key::shaping(
                "label",
                (16.0, 0.0),
                400.0,
                None,
                (
                    crate::text::style::Family::Sans,
                    crate::text::style::Slant::Normal,
                    1000,
                ),
                (1, 0, false, ""),
                false,
            ),
            Key::shaping(
                "label",
                (16.0, 0.0),
                400.0,
                None,
                (
                    crate::text::style::Family::Sans,
                    crate::text::style::Slant::Normal,
                    1000,
                ),
                (2, 0, false, ""),
                false,
            ),
            Key::shaping(
                "label",
                (16.0, 0.0),
                400.0,
                None,
                (
                    crate::text::style::Family::Sans,
                    crate::text::style::Slant::Normal,
                    1000,
                ),
                (0, 1, false, ""),
                false,
            ),
            Key::shaping(
                "label",
                (16.0, 0.0),
                400.0,
                None,
                (
                    crate::text::style::Family::Sans,
                    crate::text::style::Slant::Normal,
                    1000,
                ),
                (0, 2, false, ""),
                false,
            ),
            Key::shaping(
                "label",
                (16.0, 0.0),
                400.0,
                None,
                (
                    crate::text::style::Family::Sans,
                    crate::text::style::Slant::Normal,
                    1000,
                ),
                (0, 0, true, ""),
                false,
            ),
        ] {
            assert!(cache.get(&changed).is_none());
        }
        assert!(
            !Key::shaping(
                &"x".repeat(MAX_ENTRY_BYTES + 1),
                (16.0, 0.0),
                400.0,
                None,
                (
                    crate::text::style::Family::Sans,
                    crate::text::style::Slant::Normal,
                    1000
                ),
                (0, 0, false, ""),
                false
            )
            .cacheable()
        );
        cache.clear();
        assert!(cache.entries.is_empty());
        assert_eq!(cache.text_bytes, 0);
        // Within one pass the hard bounds hold: past them a text is shaped but not kept.
        for i in 0..MAX_ENTRIES + 10 {
            let shaped = cache.insert(key(&i.to_string()), layout(), None);
            assert_eq!(shaped.shape_id().is_some(), i < MAX_ENTRIES);
        }
        assert_eq!(cache.entries.len(), MAX_ENTRIES);
        cache.clear();
        for i in 0..200 {
            let text = format!("{i:04}{}", "x".repeat(16_000));
            let fits = cache.text_bytes + text.len() <= MAX_TEXT_BYTES;
            let shaped = cache.insert(key(&text), layout(), None);
            assert_eq!(shaped.shape_id().is_some(), fits);
        }
        assert!(cache.text_bytes <= MAX_TEXT_BYTES);
    }

    fn label(text: &str) -> Key {
        Key::shaping(
            text,
            (16.0, 0.0),
            400.0,
            None,
            (
                crate::text::style::Family::Sans,
                crate::text::style::Slant::Normal,
                1000,
            ),
            (0, 0, false, ""),
            false,
        )
    }

    #[test]
    fn a_page_of_thousands_of_texts_keeps_every_shape_from_frame_to_frame() {
        let mut cache = TextCache::default();
        let page = crate::protocol::limits::NODES;
        let frame = |cache: &mut TextCache, texts: std::ops::Range<usize>| {
            cache.begin_frame();
            let mut ids = Vec::new();
            for i in texts {
                let shaped = match cache.get(&label(&i.to_string())) {
                    Some(hit) => hit,
                    None => cache.insert(label(&i.to_string()), Layout::default(), None),
                };
                ids.push(shaped.shape_id().unwrap());
            }
            ids
        };
        let first = frame(&mut cache, 0..page);
        assert_eq!(frame(&mut cache, 0..page), first, "every text hits");
        // A page whose texts all change keeps working, and a new frame drops only what the last
        // one did not show.
        frame(&mut cache, page..2 * page);
        let after = frame(&mut cache, page..2 * page);
        assert!(cache.entries.len() <= page);
        assert!(cache.get(&label("0")).is_none());
        assert_eq!(frame(&mut cache, page..2 * page), after);
    }

    #[test]
    fn line_breaks_and_cuts_a_frame_still_uses_survive_the_trim() {
        let mut cache = TextCache::default();
        let mut kept = cache.insert(label("kept"), Layout::default(), None);
        let shape = kept.shape_id().unwrap();
        cache.break_lines(&mut kept, Some(100.0), None);
        cache.keep_cut((shape, 40.0, Some(1), false), None);
        let mut other = cache.insert(label("other"), Layout::default(), None);
        for width in 0..MAX_BROKEN {
            cache.break_lines(&mut other, Some(width as f32), None);
        }
        assert_eq!(cache.broken.len(), MAX_BROKEN, "the hard bound holds");
        cache.begin_frame();
        let mut again = cache.get(&label("kept")).unwrap();
        cache.break_lines(&mut again, Some(100.0), None);
        assert!(Arc::ptr_eq(&kept.layout, &again.layout));
        assert!(cache.cut((shape, 40.0, Some(1), false)).is_some());
        cache.begin_frame();
        assert_eq!(
            cache.broken.len(),
            1,
            "only the last frame's breaks are kept"
        );
        assert!(cache.cut((shape, 40.0, Some(1), false)).is_some());
    }

    #[test]
    fn line_breaks_are_shared_across_frames_by_width_and_alignment() {
        let key = Key::shaping(
            "label",
            (16.0, 0.0),
            400.0,
            None,
            (
                crate::text::style::Family::Sans,
                crate::text::style::Slant::Normal,
                1000,
            ),
            (0, 0, false, ""),
            false,
        );
        let mut cache = TextCache::default();
        let mut first = cache.insert(key.clone(), Layout::default(), None);
        cache.break_lines(&mut first, Some(100.0), Some(parley::Alignment::Center));
        let mut again = cache.get(&key).unwrap();
        cache.break_lines(&mut again, Some(100.0), Some(parley::Alignment::Center));
        assert!(Arc::ptr_eq(&first.layout, &again.layout));
        cache.break_lines(&mut again, Some(80.0), Some(parley::Alignment::Center));
        assert!(!Arc::ptr_eq(&first.layout, &again.layout));
        let mut owned = ShapedText::owned(Layout::default(), None);
        cache.break_lines(&mut owned, Some(100.0), None);
        assert_eq!(
            cache.broken.len(),
            2,
            "an uncached text leaves nothing behind"
        );
    }
}
