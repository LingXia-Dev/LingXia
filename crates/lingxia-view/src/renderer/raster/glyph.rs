//! Glyphs rendered once and reused across frames: coverage masks from outlines, and images
//! for colour glyphs.
use super::canvas::IRect;
use super::color_glyph::GlyphImage;
use super::coverage::Mask;
use kurbo::{Affine, BezPath, Join, Stroke, StrokeOpts};
use std::cell::OnceCell;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

/// Mask bytes kept; past it the least recently used half goes.
const BUDGET: usize = 6 << 20;

/// Device sizes above this render without the cache: few repeat, and each is large.
const MAX_CACHED_SIZE: f32 = 256.0;

/// Steps of a pixel the glyph origin is placed at on each axis.
pub(crate) const SUBPIXELS: f32 = 4.0;

#[derive(Clone, PartialEq, Eq, Hash)]
struct Key {
    font: u64,
    index: u32,
    gid: u32,
    size: u32,
    skew: u32,
    embolden: u32,
    coords: Vec<i16>,
    sub: [u8; 2],
    /// The text colour, for a colour face's layers that take it; zero for other faces.
    foreground: [u8; 4],
}

/// What a glyph draws.
#[derive(Clone)]
pub(crate) enum Ink {
    /// Coverage the text colour fills.
    Mask(Arc<Mask>),
    /// Its own colours.
    Image(Arc<GlyphImage>),
}

impl Ink {
    fn bytes(&self) -> usize {
        match self {
            Self::Mask(m) => m.bytes(),
            Self::Image(i) => i.bytes(),
        }
    }
}

#[derive(Default)]
struct Cache {
    masks: HashMap<Key, (Option<Ink>, u64)>,
    /// Faces with colour glyphs (layers or bitmaps).
    colored: HashMap<(u64, u32), bool>,
    bytes: usize,
    tick: u64,
}

fn cache() -> std::sync::MutexGuard<'static, Cache> {
    static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();
    CACHE
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|p| p.into_inner())
}

/// Memory pressure: drops every cached glyph.
pub(crate) fn release() {
    let mut cache = cache();
    cache.masks = HashMap::new();
    cache.bytes = 0;
}

/// Whether `font` has colour glyphs (layers or bitmaps).
fn colored(font: &parley::FontData) -> bool {
    let key = (font.data.id(), font.index);
    if let Some(colored) = cache().colored.get(&key) {
        return *colored;
    }
    use skrifa::raw::types::Tag;
    let colored = skrifa::FontRef::from_index(font.data.as_ref(), font.index).is_ok_and(|f| {
        [b"COLR", b"CBDT", b"sbix"]
            .iter()
            .any(|tag| f.table_data(Tag::new(tag)).is_some())
    });
    cache().colored.insert(key, colored);
    colored
}

/// One run's glyphs, at one device size.
pub(crate) struct Run<'a> {
    pub font: &'a parley::FontData,
    /// Device pixels per em.
    pub size: f32,
    pub coords: &'a [i16],
    pub skew: f64,
    /// Device pixels each outline grows by, for synthetic bold.
    pub embolden: f32,
    /// The text colour, unpremultiplied.
    pub foreground: [u8; 4],
}

/// A glyph's ink, placed at its origin's whole pixel.
pub(crate) struct Placed {
    pub ink: Ink,
    pub dx: i32,
    pub dy: i32,
}

impl Run<'_> {
    /// The ink of `glyphs` (device origins), in order; a glyph that draws nothing is skipped.
    pub fn glyphs(&self, glyphs: impl Iterator<Item = (u32, f32, f32)>) -> Vec<Placed> {
        let font_key = (self.font.data.id(), self.font.index);
        let cacheable = self.size <= MAX_CACHED_SIZE;
        let color = colored(self.font);
        let foreground = if color { self.foreground } else { [0; 4] };
        let mut placed = Vec::new();
        let mut cache = cache();
        cache.tick += 1;
        let tick = cache.tick;
        let outlines = OnceCell::default();
        for (gid, x, y) in glyphs {
            let (fx, fy) = (x.floor(), y.floor());
            let sub = [
                ((x - fx) * SUBPIXELS).floor().min(SUBPIXELS - 1.0) as u8,
                ((y - fy) * SUBPIXELS).floor().min(SUBPIXELS - 1.0) as u8,
            ];
            let key = Key {
                font: font_key.0,
                index: font_key.1,
                gid,
                size: self.size.to_bits(),
                skew: (self.skew as f32).to_bits(),
                embolden: self.embolden.to_bits(),
                coords: self.coords.to_vec(),
                sub,
                foreground,
            };
            let ink = match cache.masks.get_mut(&key) {
                Some((ink, used)) => {
                    *used = tick;
                    ink.clone()
                }
                None => {
                    let ink = self.render(&outlines, gid, sub, color);
                    if cacheable {
                        cache.bytes += ink.as_ref().map_or(0, Ink::bytes) + 64;
                        cache.masks.insert(key, (ink.clone(), tick));
                        if cache.bytes > BUDGET {
                            evict(&mut cache);
                        }
                    }
                    ink
                }
            };
            if let Some(ink) = ink {
                placed.push(Placed {
                    ink,
                    dx: fx as i32,
                    dy: fy as i32,
                });
            }
        }
        placed
    }

    /// Glyph `gid` with its origin at `sub` steps into pixel `(0, 0)`: in colour when `color`
    /// and the face colours it, else its outline's coverage.
    fn render(
        &self,
        outlines: &OnceCell<Option<Outlines>>,
        gid: u32,
        sub: [u8; 2],
        color: bool,
    ) -> Option<Ink> {
        let outlines = outlines
            .get_or_init(|| Outlines::new(self.font, self.coords))
            .as_ref()?;
        let offset = [
            f64::from(sub[0]) / f64::from(SUBPIXELS),
            f64::from(sub[1]) / f64::from(SUBPIXELS),
        ];
        if color
            && let Some(font) = outlines.font()
            && let Some(image) = super::color_glyph::render(
                &font,
                gid,
                self.size,
                &outlines.coords,
                self.skew,
                offset,
                self.foreground,
            )
        {
            return (!image.rect.is_empty()).then(|| Ink::Image(Arc::new(image)));
        }
        self.mask(outlines, gid, offset)
            .map(|m| Ink::Mask(Arc::new(m)))
    }

    fn mask(&self, outlines: &Outlines, gid: u32, offset: [f64; 2]) -> Option<Mask> {
        let path = outlines.path(gid, self.size)?;
        let place = Affine::translate((offset[0], offset[1]))
            * Affine::new([1.0, 0.0, -self.skew, 1.0, 0.0, 0.0])
            * Affine::FLIP_Y;
        let limit = IRect::new(-100_000, -100_000, 100_000, 100_000);
        let mut mask = super::fill::fill(path.iter(), place, limit, 1)?;
        if self.embolden > 0.0 {
            let stroke = kurbo::stroke(
                path.iter(),
                &Stroke::new(2.0 * f64::from(self.embolden)).with_join(Join::Miter),
                &StrokeOpts::default(),
                0.05,
            );
            let pad = self.embolden.ceil() as i32 + 1;
            if let Some(grown) = super::fill::fill(stroke.iter(), place, limit, pad) {
                mask = union(&mask, &grown);
            }
        }
        Some(mask)
    }
}

/// `glyphs` (id and origin, in the run's space) of `font` at `size` as one path, for a
/// transform that does not keep glyphs upright. Each grows by `embolden`.
pub(crate) fn run_path(
    font: &parley::FontData,
    size: f32,
    coords: &[i16],
    skew: f64,
    embolden: f32,
    glyphs: impl Iterator<Item = (u32, f32, f32)>,
) -> Option<BezPath> {
    let outlines = Outlines::new(font, coords)?;
    let mut run = BezPath::new();
    for (gid, x, y) in glyphs {
        let Some(mut path) = outlines.path(gid, size) else {
            continue;
        };
        if embolden > 0.0 {
            path = crate::text::outlines::grown(&path, f64::from(embolden));
        }
        let place = Affine::translate((f64::from(x), f64::from(y)))
            * Affine::new([1.0, 0.0, -skew, 1.0, 0.0, 0.0])
            * Affine::FLIP_Y;
        run.extend((place * path).elements().iter().copied());
    }
    (!run.elements().is_empty()).then_some(run)
}

/// The larger coverage of either mask at each pixel.
fn union(a: &Mask, b: &Mask) -> Mask {
    let ra = IRect::new(a.x, a.y, a.x + a.w as i32, a.y + a.h as i32);
    let rb = IRect::new(b.x, b.y, b.x + b.w as i32, b.y + b.h as i32);
    let r = ra.union(&rb);
    let mut out = Mask {
        x: r.x0,
        y: r.y0,
        w: r.width(),
        h: r.height(),
        data: vec![0; r.area()],
    };
    for m in [a, b] {
        for row in 0..m.h {
            let y = m.y + row as i32 - r.y0;
            let start = y as usize * out.w + (m.x - r.x0) as usize;
            for (o, c) in out.data[start..start + m.w]
                .iter_mut()
                .zip(&m.data[row * m.w..(row + 1) * m.w])
            {
                *o = (*o).max(*c);
            }
        }
    }
    out
}

fn evict(cache: &mut Cache) {
    let mut ticks: Vec<u64> = cache.masks.values().map(|(_, t)| *t).collect();
    ticks.sort_unstable();
    let cut = ticks[ticks.len() / 2];
    cache.masks.retain(|_, (_, t)| *t > cut);
    cache.bytes = cache
        .masks
        .values()
        .map(|(ink, _)| ink.as_ref().map_or(0, Ink::bytes) + 64)
        .sum();
}

/// A face at one variation instance.
struct Outlines {
    data: parley::fontique::Blob<u8>,
    index: u32,
    coords: Vec<skrifa::instance::NormalizedCoord>,
}

impl Outlines {
    fn new(font: &parley::FontData, coords: &[i16]) -> Option<Self> {
        skrifa::FontRef::from_index(font.data.as_ref(), font.index).ok()?;
        Some(Self {
            data: font.data.clone(),
            index: font.index,
            coords: coords
                .iter()
                .map(|value| skrifa::instance::NormalizedCoord::from_bits(*value))
                .collect(),
        })
    }

    fn font(&self) -> Option<skrifa::FontRef<'_>> {
        skrifa::FontRef::from_index(self.data.as_ref(), self.index).ok()
    }

    /// Glyph `gid` at `size` pixels per em, y up.
    fn path(&self, gid: u32, size: f32) -> Option<BezPath> {
        use skrifa::MetadataProvider;
        use skrifa::outline::DrawSettings;
        let font = self.font()?;
        let glyph = font.outline_glyphs().get(skrifa::GlyphId::new(gid))?;
        let mut pen = Pen(BezPath::new());
        glyph
            .draw(
                DrawSettings::unhinted(skrifa::instance::Size::new(size), self.coords.as_slice()),
                &mut pen,
            )
            .ok()?;
        Some(pen.0)
    }
}

#[derive(Default)]
pub(super) struct Pen(pub BezPath);

impl skrifa::outline::OutlinePen for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to((f64::from(x), f64::from(y)));
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to((f64::from(x), f64::from(y)));
    }
    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        self.0.quad_to(
            (f64::from(cx0), f64::from(cy0)),
            (f64::from(x), f64::from(y)),
        );
    }
    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        self.0.curve_to(
            (f64::from(cx0), f64::from(cy0)),
            (f64::from(cx1), f64::from(cy1)),
            (f64::from(x), f64::from(y)),
        );
    }
    fn close(&mut self) {
        self.0.close_path();
    }
}
