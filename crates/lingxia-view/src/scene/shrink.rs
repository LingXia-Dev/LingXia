//! Photos scaled down to the size they are drawn at.
use image::{DynamicImage, ImageBuffer};

/// `image` at `width × height`, neither larger than its own: what `resize_exact` gives with
/// the triangle filter, to a level a channel. That one turns every channel into floats, and
/// a photo kept a little core busy for seconds.
pub(super) fn shrink(image: DynamicImage, width: u32, height: u32) -> DynamicImage {
    let from = [image.width() as usize, image.height() as usize];
    let to = [width as usize, height as usize];
    macro_rules! scaled {
        ($kind:ident, $channels:literal, $pixels:expr) => {
            DynamicImage::$kind(
                ImageBuffer::from_raw(width, height, scale::<$channels>(&$pixels, from, to))
                    .expect("a buffer of the size asked for"),
            )
        };
    }
    match image {
        DynamicImage::ImageLuma8(pixels) => scaled!(ImageLuma8, 1, pixels),
        DynamicImage::ImageLumaA8(pixels) => scaled!(ImageLumaA8, 2, pixels),
        DynamicImage::ImageRgb8(pixels) => scaled!(ImageRgb8, 3, pixels),
        DynamicImage::ImageRgba8(pixels) => scaled!(ImageRgba8, 4, pixels),
        deep if deep.color().has_alpha() => {
            shrink(DynamicImage::ImageRgba8(deep.into_rgba8()), width, height)
        }
        deep => shrink(DynamicImage::ImageRgb8(deep.into_rgb8()), width, height),
    }
}

/// What the source pixels of one target pixel weigh, together [`WHOLE`].
struct Taps {
    first: usize,
    weights: Vec<u32>,
}

const WHOLE: u32 = 1 << 16;

fn taps(from: usize, to: usize) -> Vec<Taps> {
    let ratio = from as f64 / to as f64;
    let reach = ratio.max(1.0);
    (0..to)
        .map(|at| {
            let center = (at as f64 + 0.5) * ratio;
            let first = ((center - reach).floor().max(0.0) as usize).min(from - 1);
            let end = ((center + reach).ceil() as usize).clamp(first + 1, from);
            let parts: Vec<f64> = (first..end)
                .map(|i| (1.0 - (i as f64 + 0.5 - center).abs() / reach).max(0.0))
                .collect();
            let sum: f64 = parts.iter().sum();
            let mut weights: Vec<u32> = parts
                .iter()
                .map(|part| (part / sum * f64::from(WHOLE)).round() as u32)
                .collect();
            // Rounding leaves the whole a little off: the heaviest makes up for it, so an
            // even colour stays what it is, or the heaviest few of very many.
            let mut off = i64::from(WHOLE) - weights.iter().copied().map(i64::from).sum::<i64>();
            while off != 0
                && let Some(heaviest) = weights.iter_mut().max()
            {
                let given = (i64::from(*heaviest) + off).max(0);
                off -= given - i64::from(*heaviest);
                *heaviest = given as u32;
            }
            Taps { first, weights }
        })
        .collect()
}

fn scale<const N: usize>(px: &[u8], from: [usize; 2], to: [usize; 2]) -> Vec<u8> {
    let [columns, rows] = [taps(from[0], to[0]), taps(from[1], to[1])];
    let stride = from[0] * N;
    let mut out = vec![0u8; to[0] * to[1] * N];
    // One target row at the source's width: 24 bits a channel, then 14.
    let mut sums = vec![0u32; stride];
    let mut row = vec![[0u16; N]; from[0]];
    for (out, down) in out.chunks_exact_mut(to[0] * N).zip(&rows) {
        sums.fill(0);
        for (source, &weight) in px[down.first * stride..]
            .chunks_exact(stride)
            .zip(&down.weights)
        {
            for (sum, &channel) in sums.iter_mut().zip(source) {
                *sum += u32::from(channel) * weight;
            }
        }
        for (pixel, sums) in row.iter_mut().zip(sums.as_chunks::<N>().0) {
            *pixel = sums.map(|sum| ((sum + (1 << 9)) >> 10) as u16);
        }
        for (out, across) in out.as_chunks_mut::<N>().0.iter_mut().zip(&columns) {
            let mut sum = [1u32 << 21; N];
            for (pixel, &weight) in row[across.first..].iter().zip(&across.weights) {
                for (sum, &channel) in sum.iter_mut().zip(pixel) {
                    *sum += u32::from(channel) * weight;
                }
            }
            *out = sum.map(|sum| (sum >> 22) as u8);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::imageops::FilterType::Triangle;

    fn noise(width: u32, height: u32) -> image::RgbaImage {
        let mut seed = 7u32;
        ImageBuffer::from_fn(width, height, |x, y| {
            image::Rgba(std::array::from_fn(|c| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                // Edges and flats beside the noise.
                match (x / 16 + y / 16 + c as u32) % 3 {
                    0 => 255,
                    1 => 0,
                    _ => (seed >> 24) as u8,
                }
            }))
        })
    }

    #[test]
    fn a_shrunk_photo_matches_the_image_crates_triangle_filter() {
        for (from, to) in [
            ((1, 1), (1, 1)),
            ((64, 48), (64, 47)),
            ((300, 200), (151, 101)),
            ((317, 211), (40, 25)),
            ((500, 3), (17, 1)),
            ((3, 500), (1, 60)),
        ] {
            let rgba = DynamicImage::ImageRgba8(noise(from.0, from.1));
            for image in [
                DynamicImage::ImageLuma8(rgba.to_luma8()),
                DynamicImage::ImageLumaA8(rgba.to_luma_alpha8()),
                DynamicImage::ImageRgb8(rgba.to_rgb8()),
                DynamicImage::ImageRgb16(rgba.to_rgb16()),
                rgba,
            ] {
                let color = image.color();
                let want = image.resize_exact(to.0, to.1, Triangle).into_rgba8();
                let got = shrink(image, to.0, to.1);
                assert_eq!(got.color().has_alpha(), color.has_alpha());
                let got = got.into_rgba8();
                assert_eq!(got.dimensions(), to);
                let off = got.iter().zip(want.iter()).map(|(a, b)| a.abs_diff(*b));
                assert!(off.max() <= Some(1), "{color:?} {from:?} to {to:?}");
            }
        }
    }

    #[test]
    fn the_weights_of_one_pixel_make_a_whole() {
        for from in 1..4096 {
            for taps in taps(from, 1) {
                assert_eq!(taps.weights.iter().sum::<u32>(), WHOLE, "{from} to 1");
            }
        }
    }

    #[test]
    fn an_even_colour_stays_what_it_is() {
        for level in [0, 1, 127, 254, 255] {
            let even = ImageBuffer::from_pixel(997, 613, image::Rgb([level; 3]));
            let got = shrink(DynamicImage::ImageRgb8(even), 83, 59);
            assert!(got.into_rgb8().iter().all(|c| *c == level));
        }
    }
}
