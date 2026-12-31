//! Glyphs whose outlines the font data does not carry (Apple's hvgl faces): shaped from the
//! font's own tables like any face, outlined by the platform and filled as cached paths.
use crate::text::Glyph;
use kurbo::{Affine, BezPath, Shape};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

pub use parley::{FontData, fontique::Blob};

/// A platform's glyph outlines for faces it can draw and the font data cannot.
pub trait GlyphOutlines: Send + Sync {
    /// Glyph `gid` of `font` in font units with y up, at the normalized variation `coords`
    /// (F2Dot14 bits); `None` when there is no outline for it. `file` is where the face was
    /// registered from, when it was.
    fn outline(
        &self,
        font: &FontData,
        file: Option<&std::path::Path>,
        gid: u16,
        coords: &[i16],
    ) -> Option<BezPath>;
}

pub(super) fn files() -> std::sync::MutexGuard<'static, HashMap<u64, std::path::PathBuf>> {
    static FILES: OnceLock<Mutex<HashMap<u64, std::path::PathBuf>>> = OnceLock::new();
    FILES
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|p| p.into_inner())
}

/// The file blob `id` was read from, for a platform that opens faces by file.
pub(crate) fn note_file(id: u64, path: &std::path::Path) {
    files().insert(id, path.to_owned());
}

static PROVIDER: OnceLock<Box<dyn GlyphOutlines>> = OnceLock::new();

/// Installs the platform's outlines; the first call wins.
pub fn set_glyph_outlines(provider: Box<dyn GlyphOutlines>) {
    let _ = PROVIDER.set(provider);
}

/// A platform whose every glyph is a square of a thousand units.
#[cfg(test)]
pub(crate) fn outline_squares() {
    struct Squares;
    impl GlyphOutlines for Squares {
        fn outline(
            &self,
            _: &FontData,
            _: Option<&std::path::Path>,
            _: u16,
            _: &[i16],
        ) -> Option<BezPath> {
            Some(kurbo::Rect::new(0.0, 0.0, 1000.0, 1000.0).to_path(0.1))
        }
    }
    set_glyph_outlines(Box::new(Squares));
}

/// Glyph paths kept per face; past it the least recently used quarter goes.
const FACE_GLYPHS: usize = 2048;
/// Variation instances kept per face; past it the face starts over.
const MAX_VARIATIONS: usize = 64;

type FaceKey = (u64, u32);

struct Face {
    /// No glyf, CFF or CFF2: only the platform can outline it.
    external: bool,
    units_per_em: f64,
    /// The weight a face without a weight axis is drawn at.
    weight: Option<f32>,
    /// Glyph and variation (an index into `variations`) to its path and when it was last used.
    glyphs: HashMap<(u16, usize), (Arc<BezPath>, u64)>,
    /// The variation coordinates glyphs were outlined at; few per face.
    variations: Vec<Vec<i16>>,
    tick: u64,
}

impl Face {
    fn variation(&self, coords: &[i16]) -> Option<usize> {
        self.variations.iter().position(|known| known == coords)
    }
}

fn faces() -> std::sync::MutexGuard<'static, HashMap<FaceKey, Face>> {
    static FACES: OnceLock<Mutex<HashMap<FaceKey, Face>>> = OnceLock::new();
    FACES
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|p| p.into_inner())
}

fn with_face<T>(font: &parley::FontData, work: impl FnOnce(&mut Face) -> T) -> T {
    let mut faces = faces();
    let face = faces
        .entry((font.data.id(), font.index))
        .or_insert_with(|| describe(font));
    work(face)
}

fn describe(font: &parley::FontData) -> Face {
    use skrifa::raw::{TableProvider, types::Tag};
    let parsed = skrifa::FontRef::from_index(font.data.as_ref(), font.index).ok();
    let has = |tag: &[u8; 4]| {
        parsed
            .as_ref()
            .is_some_and(|f| f.table_data(Tag::new(tag)).is_some())
    };
    Face {
        external: !has(b"glyf")
            && !has(b"CFF ")
            && !has(b"CFF2")
            && (has(b"hvgl") || has(&crate::text::fonts::HIDDEN_HVGL)),
        units_per_em: parsed
            .as_ref()
            .and_then(|f| f.head().ok())
            .map_or(1000.0, |head| f64::from(head.units_per_em())),
        weight: parsed.as_ref().and_then(|f| {
            use skrifa::MetadataProvider;
            let fixed = f.axes().get_by_tag(Tag::new(b"wght")).is_none();
            fixed.then(|| f.attributes().weight.value())
        }),
        glyphs: HashMap::new(),
        variations: Vec::new(),
        tick: 0,
    }
}

/// Whether `font`'s glyphs are drawn from platform outlines.
pub(crate) fn external(font: &parley::FontData) -> bool {
    with_face(font, |face| face.external)
}

/// Whether the run's bold is synthesized. fontique starts at more than 200 above the face, which
/// leaves semibold regular over a face that has only regular, as many Android phones have for
/// Chinese; Android itself starts at 200 above, from semibold.
pub(crate) fn emboldens(run: &parley::layout::Run<'_, impl parley::Brush>) -> bool {
    let wanted = run.font_attrs().weight.value();
    run.synthesis().embolden()
        || wanted >= 600.0
            && with_face(run.font(), |face| face.weight).is_some_and(|own| wanted - own >= 200.0)
}

/// Outlines a glyph the face has not kept, outside the faces lock, and keeps it.
fn outline(
    provider: &dyn GlyphOutlines,
    font: &parley::FontData,
    gid: u16,
    coords: &[i16],
) -> Option<Arc<BezPath>> {
    let file = files().get(&font.data.id()).cloned();
    let path = Arc::new(provider.outline(font, file.as_deref(), gid, coords)?);
    with_face(font, |face| {
        if face.glyphs.len() >= FACE_GLYPHS {
            let mut ticks: Vec<u64> = face.glyphs.values().map(|(_, t)| *t).collect();
            ticks.sort_unstable();
            let cut = ticks[FACE_GLYPHS / 4];
            face.glyphs.retain(|_, (_, t)| *t > cut);
        }
        let variation = face.variation(coords).unwrap_or_else(|| {
            if face.variations.len() >= MAX_VARIATIONS {
                face.variations.clear();
                face.glyphs.clear();
            }
            face.variations.push(coords.to_vec());
            face.variations.len() - 1
        });
        face.glyphs
            .insert((gid, variation), (path.clone(), face.tick));
    });
    Some(path)
}

/// Font units to the run's pixels for one glyph: its origin, the synthesized slant, the size.
fn placement(glyph: &Glyph, size: f32, units_per_em: f64, skew: f64) -> Affine {
    let scale = f64::from(size) / units_per_em;
    Affine::translate((f64::from(glyph.x), f64::from(glyph.y)))
        * Affine::new([1.0, 0.0, -skew, 1.0, 0.0, 0.0])
        * Affine::scale_non_uniform(scale, -scale)
}

/// A glyph's outline grown by `reach` on every side, as synthesized bold draws it.
pub(crate) fn grown(path: &BezPath, reach: f64) -> BezPath {
    let grow = kurbo::Diagonal2::new(reach, reach);
    kurbo::expand_path(path, grow, kurbo::Join::Miter, 4.0, reach * 0.1)
}

/// The run's glyphs as one path in run coordinates; `None` without platform outlines.
pub(crate) fn run_path(
    font: &parley::FontData,
    size: f32,
    coords: &[i16],
    skew: f64,
    embolden: bool,
    glyphs: &[Glyph],
) -> Option<BezPath> {
    let provider = PROVIDER.get()?;
    // One lock for the run's kept glyphs; only the missing ones are outlined.
    let (units, kept) = with_face(font, |face| {
        face.tick += 1;
        let tick = face.tick;
        let variation = face.variation(coords);
        let kept: Vec<_> = glyphs
            .iter()
            .map(|glyph| {
                let gid = u16::try_from(glyph.id).ok()?;
                let entry = face.glyphs.get_mut(&(gid, variation?))?;
                entry.1 = tick;
                Some(entry.0.clone())
            })
            .collect();
        (face.units_per_em, kept)
    });
    let mut run = BezPath::new();
    for (glyph, path) in glyphs.iter().zip(kept) {
        let Ok(gid) = u16::try_from(glyph.id) else {
            continue;
        };
        let Some(path) = path.or_else(|| outline(provider.as_ref(), font, gid, coords)) else {
            continue;
        };
        let path = if embolden {
            // The reach is of the size: the same share of an em in the font's own units.
            Arc::new(grown(
                &path,
                f64::from(crate::scene::paint::embolden_reach(units as f32)),
            ))
        } else {
            path
        };
        let placement = placement(glyph, size, units, skew);
        run.extend(path.elements().iter().map(|element| placement * *element));
    }
    (!run.elements().is_empty()).then_some(run)
}

/// Writes a glyph's outline into a path.
struct Pen(BezPath);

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

/// The run's glyph outlines as one path in run coordinates, from any face: the font's own
/// outlines, else the platform's. Colour and bitmap glyphs give only what outline they have.
/// `embolden` grows them as the renderers grow a text's.
pub(crate) fn glyph_path(
    font: &parley::FontData,
    size: f32,
    coords: &[i16],
    skew: f64,
    embolden: bool,
    glyphs: &[Glyph],
) -> Option<BezPath> {
    use skrifa::{
        FontRef, GlyphId, MetadataProvider,
        instance::{NormalizedCoord, Size},
        outline::DrawSettings,
    };
    if external(font) {
        return run_path(font, size, coords, skew, embolden, glyphs);
    }
    let face = FontRef::from_index(font.data.as_ref(), font.index).ok()?;
    let coords: Vec<NormalizedCoord> = coords
        .iter()
        .map(|value| NormalizedCoord::from_bits(*value))
        .collect();
    let outlines = face.outline_glyphs();
    let mut run = BezPath::new();
    for glyph in glyphs {
        let Some(outline) = outlines.get(GlyphId::new(glyph.id)) else {
            continue;
        };
        let mut pen = Pen(BezPath::new());
        let settings = DrawSettings::unhinted(Size::new(size), coords.as_slice());
        if outline.draw(settings, &mut pen).is_err() {
            continue;
        }
        if embolden {
            let reach = crate::scene::paint::embolden_reach(size);
            pen.0 = grown(&pen.0, f64::from(reach));
        }
        // Drawn in pixels already: one pixel per unit.
        let placed = placement(glyph, size, f64::from(size), skew) * pen.0;
        run.extend(placed.elements().iter().copied());
    }
    (!run.elements().is_empty()).then_some(run)
}

/// Ink bounds of the run, `[x0, y0, x1, y1]`, from the outlines before they are made bold.
pub(crate) fn run_ink(
    font: &parley::FontData,
    size: f32,
    coords: &[i16],
    skew: f64,
    glyphs: &[Glyph],
) -> Option<[f32; 4]> {
    let bounds = run_path(font, size, coords, skew, false, glyphs)?.bounding_box();
    Some([
        bounds.x0 as f32,
        bounds.y0 as f32,
        bounds.x1 as f32,
        bounds.y1 as f32,
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_glyph_lands_at_its_origin_scaled_flipped_and_slanted() {
        let glyph = Glyph {
            id: 1,
            x: 10.0,
            y: 20.0,
        };
        let place = placement(&glyph, 16.0, 1000.0, 0.25);
        // The baseline origin stays put; a point one em up lands one em above, slanted right.
        let origin = place * kurbo::Point::new(0.0, 0.0);
        let top = place * kurbo::Point::new(0.0, 1000.0);
        assert_eq!((origin.x, origin.y), (10.0, 20.0));
        assert!((top.y - 4.0).abs() < 1e-9 && (top.x - 14.0).abs() < 1e-9);
    }
}
