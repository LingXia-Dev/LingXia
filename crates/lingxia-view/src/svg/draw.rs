//! Drawing a parsed SVG. The rasterizer counts quarter rows in an `i32`, so an anti-aliased shape
//! that begins 2^29 pixels above its canvas and reaches it is drawn from a row that is not there:
//! a panic, and often a second one while the first unwinds, which ends the process. One that ends
//! as far below may be left out of the picture, and nothing worse.
use super::{budget, too_large};
use crate::{pixmap::Pixmap, renderer::svg_raster, scene::image::ImageError};
use usvg::{
    ClipPath, Group, ImageKind, Mask, Node, Paint, Transform, filter, tiny_skia_path::Rect,
};

/// How far above the canvas a shape that reaches it may begin, in pixels: half of what breaks. A
/// group drawn into a layer counts from there, but resvg keeps that within three canvas sizes.
const FAR: f64 = (1u64 << 28) as f64;
/// The pixels kept in memory while it draws, 32 MB, and the work, about half a second on a laptop,
/// from which on a picture counts as large.
const LARGE: [u64; 2] = [8 << 20, 500_000_000];

/// An SVG found to be drawable, at a size.
pub struct Picture {
    tree: usvg::Tree,
    at: Transform,
    size: (u32, u32),
    counted: [u64; 2],
}

impl Picture {
    /// `tree` as it is drawn at `at` into a picture of `asked`. One that takes too
    /// much memory or time for that is drawn smaller as a whole, down to 256 pixels on the longer
    /// side; refused is what is too much there too, or has a shape too tall for the rasterizer.
    pub fn new(tree: usvg::Tree, at: Transform, asked: (u32, u32)) -> Result<Self, ImageError> {
        let (size, counted) = budget::fit(&tree, at, asked)
            .ok_or_else(|| too_large("drawing it takes too much memory or time"))?;
        if size != asked {
            log::debug!(
                target: "lingxia_view",
                "an SVG is drawn at {}×{} instead of {}×{}: it takes too much memory or time",
                size.0, size.1, asked.0, asked.1
            );
        }
        let at = budget::resized(at, asked, size);
        if !group(tree.root(), at) {
            return Err(too_large("a shape begins too far above it"));
        }
        Ok(Self {
            tree,
            at,
            size,
            counted,
        })
    }

    /// Whether drawing takes so much memory that two should not draw at once, or so long that
    /// other images should not wait for it.
    pub(crate) fn large(&self) -> bool {
        self.counted[0] > LARGE[0] || self.counted[1] > LARGE[1]
    }

    pub fn draw(self) -> Result<Pixmap, ImageError> {
        let whole = self.draw_at(self.size);
        let longer = self.size.0.max(self.size.1);
        if whole.is_ok() || longer <= budget::SMALLEST {
            return whole;
        }
        // The rasterizer found more in it than was counted.
        let side =
            |side: u32| (u64::from(side) * u64::from(budget::SMALLEST) / u64::from(longer)) as u32;
        self.draw_at((side(self.size.0).max(1), side(self.size.1).max(1)))
    }

    fn draw_at(&self, size: (u32, u32)) -> Result<Pixmap, ImageError> {
        let side = |side: u32| {
            u16::try_from(side)
                .ok()
                .filter(|side| *side > 0)
                .ok_or_else(|| too_large("it has no pixels, or too many"))
        };
        let at = budget::resized(self.at, self.size, size);
        let at = kurbo::Affine::new([at.sx, at.ky, at.kx, at.sy, at.tx, at.ty].map(f64::from));
        svg_raster::render(&self.tree, at, side(size.0)?, side(size.1)?)
            .map_err(|error| too_large(&error))
    }

    /// Drawn with straight alpha, as an icon is taken.
    pub fn draw_straight(self) -> Result<image::RgbaImage, ImageError> {
        let pixels = self.draw()?;
        let (width, height) = (u32::from(pixels.width()), u32::from(pixels.height()));
        let pixels = pixels.take_rgba8(peniko::ImageAlphaType::Alpha);
        image::RgbaImage::from_raw(width, height, pixels)
            .ok_or_else(|| too_large("it has no pixels"))
    }
}

/// Whether everything a group draws can be drawn, each thing where resvg places it.
fn group(group: &Group, at: Transform) -> bool {
    group.children().iter().all(|node| match node {
        Node::Group(inner) => {
            let at = at.pre_concat(inner.transform());
            self::group(inner, at)
                && inner.clip_path().is_none_or(|clip| self::clip(clip, at))
                && inner.mask().is_none_or(|mask| self::mask(mask, at))
                && inner
                    .filters()
                    .iter()
                    .all(|filter| self::filter(filter, at))
        }
        Node::Path(path) => {
            let fill = path.fill().map(|fill| fill.paint());
            let stroke = path.stroke().map(|stroke| stroke.paint());
            let outside = path.stroke().map_or(0.0, |stroke| {
                let miter = match stroke.linejoin() {
                    usvg::LineJoin::Miter | usvg::LineJoin::MiterClip => stroke.miterlimit().get(),
                    _ => 1.0,
                };
                // The corner of a square cap is farther out than half the width.
                stroke.width().get() / 2.0 * miter.max(std::f32::consts::SQRT_2)
            });
            !path.is_visible()
                || shape(path.data().bounds(), outside, at)
                    && [fill, stroke]
                        .into_iter()
                        .flatten()
                        .all(|paint| match paint {
                            Paint::Pattern(pattern) => {
                                let (x, y) = at.pre_concat(pattern.transform()).get_scale();
                                self::group(pattern.root(), Transform::from_scale(x, y))
                            }
                            _ => true,
                        })
        }
        Node::Image(image) => match image.kind() {
            ImageKind::SVG(tree) => self::group(tree.root(), at),
            _ => {
                let size = image.size();
                Rect::from_xywh(0.0, 0.0, size.width(), size.height())
                    .is_some_and(|picture| shape(picture, 0.0, at))
            }
        },
        Node::Text(text) => self::group(text.flattened(), at),
    })
}

fn clip(clip: &ClipPath, at: Transform) -> bool {
    group(clip.root(), at.pre_concat(clip.transform()))
        && clip.clip_path().is_none_or(|clip| self::clip(clip, at))
}

fn mask(mask: &Mask, at: Transform) -> bool {
    shape(mask.rect().to_rect(), 0.0, at)
        && group(mask.root(), at)
        && mask.mask().is_none_or(|mask| self::mask(mask, at))
}

fn filter(filter: &filter::Filter, at: Transform) -> bool {
    filter.primitives().iter().all(|primitive| {
        let filter::Kind::Image(image) = primitive.kind() else {
            return true;
        };
        // Without a region resvg draws nothing.
        primitive.rect().transform(at).is_none_or(|region| {
            let (x, y) = at.get_scale();
            group(
                image.root(),
                Transform::from_row(x, 0.0, 0.0, y, region.x(), region.y()),
            )
        })
    })
}

/// Whether a shape that reaches `outside` its bounds stays on one side of a line [`FAR`] above the
/// canvas. Only one that crosses it can begin beyond and still be drawn.
fn shape(bounds: Rect, outside: f32, at: Transform) -> bool {
    let [left, top, right, bottom, outside, skew, scale, moved] = [
        bounds.left(),
        bounds.top(),
        bounds.right(),
        bounds.bottom(),
        outside,
        at.ky,
        at.sy,
        at.ty,
    ]
    .map(f64::from);
    let across = [(left - outside) * skew, (right + outside) * skew];
    let down = [(top - outside) * scale, (bottom + outside) * scale];
    let least = across[0].min(across[1]) + down[0].min(down[1]) + moved;
    let most = across[0].max(across[1]) + down[0].max(down[1]) + moved;
    // The rasterizer adds these up in `f32`.
    let error = [across[0], across[1], down[0], down[1], moved]
        .into_iter()
        .fold(0.0, |most: f64, part| most.max(part.abs()))
        * 1e-6;
    least - error >= -FAR || most + error <= -FAR
}
