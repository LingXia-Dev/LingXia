//! Drawing a parsed SVG. The rasterizer counts quarter rows in an `i32`, so an anti-aliased shape
//! that begins 2^29 pixels above its canvas and reaches it is drawn from a row that is not there:
//! a panic, and often a second one while the first unwinds, which ends the process. One that ends
//! as far below may be left out of the picture, and nothing worse.
use crate::scene::image::{ImageError, ImageErrorCode};
use resvg::{
    tiny_skia::{PixmapMut, Rect, Transform},
    usvg::{self, ClipPath, Group, ImageKind, Mask, Node, Paint, filter},
};

/// How far above the canvas a shape that reaches it may begin, in pixels: half of what breaks. A
/// group drawn into a layer counts from there, but resvg keeps that within three canvas sizes.
const FAR: f64 = (1u64 << 28) as f64;

/// Draws `tree` as `resvg::render` does, or refuses one with a shape too tall for the rasterizer.
/// It counts as large as it is drawn, so `transform` decides with the document.
pub fn draw(
    tree: &usvg::Tree,
    transform: Transform,
    canvas: &mut PixmapMut,
) -> Result<(), ImageError> {
    if !group(tree.root(), transform) {
        return Err(ImageError::new(
            ImageErrorCode::TooLarge,
            "the SVG is refused: a shape begins too far above it",
        ));
    }
    resvg::render(tree, transform, canvas);
    Ok(())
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
