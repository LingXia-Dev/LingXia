//! Color transforms on premultiplied sRGB pixels; no image loading or style parsing.

/// Saturation multiplier and optional premultiplied luminance clamp `[min_luma, max_luma]`:
/// 0 saturation is grayscale, 1 is unchanged, 1.8 is 180%; `[0.0, 1.0]` is unclamped.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Saturation {
    amount: f32,
    min_luma: f32,
    max_luma: f32,
}

impl Saturation {
    pub fn new(amount: f32) -> Result<Self, String> {
        Self::with_luma_clamp(amount, 0.0, 1.0)
    }

    pub fn with_luma_clamp(amount: f32, min_luma: f32, max_luma: f32) -> Result<Self, String> {
        if !amount.is_finite() || !(0.0..=16.0).contains(&amount) {
            return Err("VIEW_FILTER: saturation must be finite and within 0..16".into());
        }
        if !min_luma.is_finite()
            || !max_luma.is_finite()
            || !(0.0..=1.0).contains(&min_luma)
            || !(0.0..=1.0).contains(&max_luma)
            || min_luma > max_luma
        {
            return Err(
                "VIEW_FILTER: brightness clamp must be finite and 0 <= min <= max <= 1".into(),
            );
        }
        Ok(Self {
            amount,
            min_luma,
            max_luma,
        })
    }

    pub fn amount(self) -> f32 {
        self.amount
    }

    pub fn luma_clamp(self) -> [f32; 2] {
        [self.min_luma, self.max_luma]
    }

    pub fn is_identity(self) -> bool {
        (self.amount - 1.0).abs() < 1e-6 && self.min_luma <= 0.0 && self.max_luma >= 1.0
    }

    /// Mutates a caller-owned intermediate; never mutate a shared image cache entry.
    pub fn apply(self, pixels: &mut crate::pixmap::Pixmap) {
        self.apply_to(pixels.data_as_u8_slice_mut());
    }

    /// [`Self::apply`] to premultiplied RGBA bytes.
    pub fn apply_to(self, bytes: &mut [u8]) {
        let clamp_luma = self.min_luma > 0.0 || self.max_luma < 1.0;
        #[cfg(target_arch = "aarch64")]
        let bytes = if clamp_luma {
            bytes
        } else {
            let (eights, rest) = bytes.as_chunks_mut::<32>();
            // SAFETY: NEON is part of the aarch64 baseline.
            unsafe { neon::saturate(eights, self.amount) };
            rest
        };
        for pixel in bytes.as_chunks_mut::<4>().0 {
            self.pixel(pixel, clamp_luma);
        }
    }

    fn pixel(self, pixel: &mut [u8], clamp_luma: bool) {
        let luminance =
            0.213 * f32::from(pixel[0]) + 0.715 * f32::from(pixel[1]) + 0.072 * f32::from(pixel[2]);
        let alpha = f32::from(pixel[3]);
        let mut rgb = [
            luminance + self.amount * (f32::from(pixel[0]) - luminance),
            luminance + self.amount * (f32::from(pixel[1]) - luminance),
            luminance + self.amount * (f32::from(pixel[2]) - luminance),
        ];
        if clamp_luma {
            let lo = self.min_luma * alpha;
            let hi = self.max_luma * alpha;
            let l = 0.213 * rgb[0] + 0.715 * rgb[1] + 0.072 * rgb[2];
            if l > hi && l > 0.0 {
                let scale = hi / l;
                for c in &mut rgb {
                    *c *= scale;
                }
            } else if l < lo {
                let lift = lo - l;
                for c in &mut rgb {
                    *c += lift;
                }
            }
        }
        for (channel, value) in pixel[..3].iter_mut().zip(rgb) {
            *channel = value.clamp(0.0, alpha).round() as u8;
        }
    }
}

/// [`Saturation::apply`] without a luma clamp, eight pixels a step with the same `f32`
/// operations in the same order, so the same bytes.
#[cfg(target_arch = "aarch64")]
mod neon {
    use std::arch::aarch64::*;

    pub(super) unsafe fn saturate(eights: &mut [[u8; 32]], amount: f32) {
        unsafe {
            for eight in eights {
                let p = vld4_u8(eight.as_ptr());
                let wide = |c: uint8x8_t| {
                    let c = vmovl_u8(c);
                    [
                        vcvtq_f32_u32(vmovl_u16(vget_low_u16(c))),
                        vcvtq_f32_u32(vmovl_high_u16(c)),
                    ]
                };
                let (r, g, b, a) = (wide(p.0), wide(p.1), wide(p.2), wide(p.3));
                let mut out = [[vdup_n_u16(0); 2]; 3];
                for half in 0..2 {
                    let luminance = vaddq_f32(
                        vaddq_f32(vmulq_n_f32(r[half], 0.213), vmulq_n_f32(g[half], 0.715)),
                        vmulq_n_f32(b[half], 0.072),
                    );
                    for (o, c) in out.iter_mut().zip([r[half], g[half], b[half]]) {
                        let v = vaddq_f32(luminance, vmulq_n_f32(vsubq_f32(c, luminance), amount));
                        let v = vminq_f32(vmaxq_f32(v, vdupq_n_f32(0.0)), a[half]);
                        o[half] = vmovn_u32(vcvtaq_u32_f32(v));
                    }
                }
                let narrow = |o: [uint16x4_t; 2]| vmovn_u16(vcombine_u16(o[0], o[1]));
                let p = uint8x8x4_t(narrow(out[0]), narrow(out[1]), narrow(out[2]), p.3);
                vst4_u8(eight.as_mut_ptr(), p);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_saturated_whole_matches_each_pixel_saturated_alone() {
        let mut pixels = crate::pixmap::Pixmap::new(37, 11);
        let mut seed = 0x9e37_79b9u32;
        for p in pixels.data_as_u8_slice_mut().as_chunks_mut::<4>().0 {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let a = (seed >> 24) as u8;
            p[3] = a;
            for (k, c) in p[..3].iter_mut().enumerate() {
                *c = ((seed >> (8 * k)) as u8).min(a);
            }
        }
        for amount in [0.0, 0.5, 1.8, 3.0] {
            let saturation = Saturation::new(amount).unwrap();
            let mut whole = pixels.clone();
            saturation.apply(&mut whole);
            let mut alone = pixels.clone();
            for p in alone.data_as_u8_slice_mut().as_chunks_mut::<4>().0 {
                saturation.pixel(p, false);
            }
            assert_eq!(
                whole.data_as_u8_slice(),
                alone.data_as_u8_slice(),
                "{amount}"
            );
        }
    }

    #[test]
    fn saturation_preserves_alpha_and_clamps_premultiplied_colors() {
        let input = [
            [200, 100, 50, 255],
            [100, 50, 25, 128],
            [0, 0, 0, 0],
            [50, 50, 50, 128],
            [255, 0, 0, 255],
            [0, 255, 0, 255],
            [0, 0, 255, 255],
        ];
        for (amount, expected) in [
            (
                0.0,
                [
                    [118, 118, 118, 255],
                    [59, 59, 59, 128],
                    [0, 0, 0, 0],
                    [50, 50, 50, 128],
                    [54, 54, 54, 255],
                    [182, 182, 182, 255],
                    [18, 18, 18, 255],
                ],
            ),
            (1.0, input),
            (
                1.8,
                [
                    [255, 86, 0, 255],
                    [128, 43, 0, 128],
                    [0, 0, 0, 0],
                    [50, 50, 50, 128],
                    [255, 0, 0, 255],
                    [0, 255, 0, 255],
                    [0, 0, 255, 255],
                ],
            ),
        ] {
            let mut pixels = crate::pixmap::Pixmap::new(input.len() as u16, 1);
            pixels
                .data_as_u8_slice_mut()
                .copy_from_slice(input.as_flattened());
            Saturation::new(amount).unwrap().apply(&mut pixels);
            assert_eq!(
                pixels.data_as_u8_slice(),
                expected.as_flattened(),
                "amount={amount}"
            );
        }
        // Brightness clamp limits bright pixels under a dark chrome material without dropping alpha.
        let mut bright = crate::pixmap::Pixmap::new(1, 1);
        bright
            .data_as_u8_slice_mut()
            .copy_from_slice(&[240, 240, 240, 255]);
        Saturation::with_luma_clamp(1.0, 0.0, 0.28)
            .unwrap()
            .apply(&mut bright);
        let px = bright.data_as_u8_slice();
        assert_eq!(px[3], 255);
        assert!(px[0] <= 72 && px[1] <= 72 && px[2] <= 72, "clamped={px:?}");
    }

    #[test]
    fn saturation_rejects_invalid_factors() {
        for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -0.1, 16.01] {
            assert!(Saturation::new(value).is_err());
        }
        assert!(Saturation::new(16.0).is_ok());
    }
}
