//! `copyExternalImageToTexture`'s texels: a bitmap's straight sRGB RGBA8 pixels in the
//! destination's format, flipped and premultiplied as asked. Encoded values carry over as they
//! are, also into `-srgb` and float formats: the destination's colour space is sRGB too.
use crate::scene::bitmap::Bitmap;
use wgpu::TextureFormat as F;

/// Formats the copy writes; others are a validation error.
pub(crate) fn supported(format: F) -> bool {
    matches!(
        format,
        F::R8Unorm
            | F::R16Float
            | F::R32Float
            | F::Rg8Unorm
            | F::Rg16Float
            | F::Rg32Float
            | F::Rgba8Unorm
            | F::Rgba8UnormSrgb
            | F::Bgra8Unorm
            | F::Bgra8UnormSrgb
            | F::Rgb10a2Unorm
            | F::Rgba16Float
            | F::Rgba32Float
    )
}

/// The `width` × `height` texels from `origin` of `source` (transparent black when there is
/// none), tightly packed rows, top row first unless `flip_y`.
pub(crate) fn texels(
    source: Option<&Bitmap>,
    origin: [u32; 2],
    [width, height]: [u32; 2],
    flip_y: bool,
    premultiply: bool,
    format: F,
) -> Vec<u8> {
    let size = format.block_copy_size(None).unwrap_or(4) as usize;
    let mut out = Vec::with_capacity(width as usize * height as usize * size);
    for row in 0..height {
        let y = if flip_y { height - 1 - row } else { row };
        for x in 0..width {
            let mut px = source.map_or([0; 4], |bitmap| {
                let at = (((origin[1] + y) * bitmap.width + origin[0] + x) * 4) as usize;
                let p = &bitmap.pixels[at..at + 4];
                [p[0], p[1], p[2], p[3]]
            });
            if premultiply && px[3] != 255 {
                let a = u16::from(px[3]);
                for c in &mut px[..3] {
                    *c = ((u16::from(*c) * a + 127) / 255) as u8;
                }
            }
            push(&mut out, px, format);
        }
    }
    out
}

fn push(out: &mut Vec<u8>, [r, g, b, a]: [u8; 4], format: F) {
    let unit = |c: u8| f32::from(c) / 255.0;
    let half = |c: u8| f16(unit(c)).to_le_bytes();
    let float = |c: u8| unit(c).to_le_bytes();
    match format {
        F::R8Unorm => out.push(r),
        F::Rg8Unorm => out.extend([r, g]),
        F::Bgra8Unorm | F::Bgra8UnormSrgb => out.extend([b, g, r, a]),
        F::Rgb10a2Unorm => {
            let ten = |c: u8| (u32::from(c) * 1023 + 127) / 255;
            let a2 = (u32::from(a) * 3 + 127) / 255;
            out.extend((ten(r) | ten(g) << 10 | ten(b) << 20 | a2 << 30).to_le_bytes());
        }
        F::R16Float => out.extend(half(r)),
        F::Rg16Float => [r, g].iter().for_each(|c| out.extend(half(*c))),
        F::Rgba16Float => [r, g, b, a].iter().for_each(|c| out.extend(half(*c))),
        F::R32Float => out.extend(float(r)),
        F::Rg32Float => [r, g].iter().for_each(|c| out.extend(float(*c))),
        F::Rgba32Float => [r, g, b, a].iter().for_each(|c| out.extend(float(*c))),
        _ => out.extend([r, g, b, a]),
    }
}

/// `value` in [0, 1] as a binary16, rounded to nearest; every k/255 is zero or a normal there.
fn f16(value: f32) -> u16 {
    if value <= 0.0 {
        return 0;
    }
    let bits = value.to_bits();
    let exponent = ((bits >> 23) & 0xff) + 15 - 127;
    let mantissa = bits & 0x7f_ffff;
    ((exponent << 10) | (mantissa >> 13)) as u16 + ((mantissa >> 12) & 1) as u16
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bitmap() -> Bitmap {
        // Top: half-transparent red; bottom: opaque blue.
        crate::scene::bitmap::from_pixels(1, 2, vec![255, 0, 0, 128, 0, 0, 255, 255]).unwrap()
    }

    #[test]
    fn straight_pixels_upload_losslessly_and_premultiply_only_when_asked() {
        let b = bitmap();
        assert_eq!(
            texels(Some(&b), [0, 0], [1, 2], false, false, F::Rgba8Unorm),
            [255, 0, 0, 128, 0, 0, 255, 255]
        );
        assert_eq!(
            texels(Some(&b), [0, 0], [1, 2], true, true, F::Bgra8Unorm),
            [255, 0, 0, 255, 0, 0, 128, 128]
        );
    }

    #[test]
    fn float_and_packed_formats_carry_the_encoded_values() {
        let b = bitmap();
        let f = texels(Some(&b), [0, 0], [1, 1], false, false, F::Rgba32Float);
        let v: Vec<f32> = f
            .as_chunks::<4>()
            .0
            .iter()
            .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
            .collect();
        assert_eq!(v, [1.0, 0.0, 0.0, 128.0 / 255.0]);
        let packed = texels(Some(&b), [0, 1], [1, 1], false, false, F::Rgb10a2Unorm);
        assert_eq!(
            u32::from_le_bytes(packed.try_into().unwrap()),
            1023 << 20 | 3 << 30
        );
        assert_eq!(
            texels(None, [0, 0], [2, 1], false, false, F::R8Unorm),
            [0, 0]
        );
        // 1.0 and 0.5 as binary16.
        assert_eq!(f16(1.0), 0x3c00);
        assert_eq!(f16(0.5), 0x3800);
        assert_eq!(f16(1.0 / 255.0), 0x1c04);
    }
}
