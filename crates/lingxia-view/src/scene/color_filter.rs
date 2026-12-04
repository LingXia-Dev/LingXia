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
        let clamp_luma = self.min_luma > 0.0 || self.max_luma < 1.0;
        for pixel in pixels.data_as_u8_slice_mut().chunks_exact_mut(4) {
            let luminance = 0.213 * f32::from(pixel[0])
                + 0.715 * f32::from(pixel[1])
                + 0.072 * f32::from(pixel[2]);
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
}

#[cfg(test)]
mod tests {
    use super::*;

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
