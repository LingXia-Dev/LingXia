//! Keeps text readable where a program chose a color close to the one behind it.

use std::sync::atomic::{AtomicU32, Ordering};

/// 1 leaves every color as it is.
static MINIMUM: AtomicU32 = AtomicU32::new(1.0_f32.to_bits());

/// Returns whether that is a change.
pub fn set_minimum(ratio: f32) -> bool {
    let ratio = if ratio.is_finite() {
        ratio.clamp(1.0, 21.0)
    } else {
        1.0
    };
    MINIMUM.swap(ratio.to_bits(), Ordering::Relaxed) != ratio.to_bits()
}

/// The ratio asked for, if any.
pub fn minimum() -> Option<f32> {
    let ratio = f32::from_bits(MINIMUM.load(Ordering::Relaxed));
    (ratio > 1.0).then_some(ratio)
}

/// Neighbours mostly have the same colors, so the last answer is kept.
pub struct Readable {
    minimum: f32,
    last: Option<([u8; 3], [u8; 3], [u8; 3])>,
}

impl Readable {
    pub fn new(minimum: f32) -> Self {
        Self {
            minimum,
            last: None,
        }
    }

    /// `text`, or the color nearest to it that is readable on `behind`.
    pub fn on(&mut self, text: [u8; 3], behind: [u8; 3]) -> [u8; 3] {
        if let Some((last_text, last_behind, answer)) = self.last
            && (last_text, last_behind) == (text, behind)
        {
            return answer;
        }
        let answer = readable(text, behind, self.minimum);
        self.last = Some((text, behind, answer));
        answer
    }
}

/// Lines and blocks join with others or with a background, and must keep their color to do so.
pub fn is_drawing(ch: char) -> bool {
    matches!(ch, '\u{2500}'..='\u{259f}' | '\u{e0b0}'..='\u{e0d7}' | '\u{1fb00}'..='\u{1fbff}')
}

fn readable(text: [u8; 3], behind: [u8; 3], minimum: f32) -> [u8; 3] {
    let back = luminance(behind);
    // The same color hides text on purpose.
    if text == behind || contrast(luminance(text), back) >= minimum {
        return text;
    }
    // Away from the background on its own side first, which keeps light text light.
    let lighter = luminance(text) >= back;
    let ends = if lighter {
        [[255; 3], [0; 3]]
    } else {
        [[0; 3], [255; 3]]
    };
    let end = ends
        .into_iter()
        .find(|end| contrast(luminance(*end), back) >= minimum)
        .unwrap_or_else(|| {
            let [first, second] = ends;
            if contrast(luminance(first), back) >= contrast(luminance(second), back) {
                first
            } else {
                second
            }
        });
    let (mut near, mut far) = (0_u16, 256_u16);
    while far - near > 1 {
        let middle = (near + far) / 2;
        if contrast(luminance(mix(text, end, middle)), back) >= minimum {
            far = middle;
        } else {
            near = middle;
        }
    }
    mix(text, end, far)
}

fn mix(from: [u8; 3], to: [u8; 3], part: u16) -> [u8; 3] {
    std::array::from_fn(|index| {
        let (from, to) = (u32::from(from[index]), u32::from(to[index]));
        ((from * u32::from(256 - part) + to * u32::from(part)) / 256) as u8
    })
}

/// As WCAG defines them.
fn luminance(color: [u8; 3]) -> f32 {
    let [r, g, b] = color.map(|part| {
        let part = f32::from(part) / 255.0;
        if part <= 0.04045 {
            part / 12.92
        } else {
            ((part + 0.055) / 1.055).powf(2.4)
        }
    });
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

fn contrast(a: f32, b: f32) -> f32 {
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_becomes_readable_and_no_more_than_that() {
        for (text, behind) in [
            ([0, 0, 238], [0, 0, 0]),
            ([255, 255, 0], [255, 255, 255]),
            ([90, 90, 90], [70, 70, 70]),
            ([128, 128, 128], [119, 119, 119]),
        ] {
            let ratio = |text| contrast(luminance(text), luminance(behind));
            assert!(ratio(text) < 4.5);
            let answer = readable(text, behind, 4.5);
            assert!(
                (4.5..5.0).contains(&ratio(answer)),
                "{answer:?} on {behind:?}"
            );
        }
    }

    #[test]
    fn readable_and_hidden_text_stay_as_they_are() {
        assert_eq!(readable([200, 200, 200], [0; 3], 4.5), [200, 200, 200]);
        assert_eq!(readable([9; 3], [9; 3], 4.5), [9; 3]);
        // No color reaches 21 on gray; the best is taken.
        assert_eq!(readable([100; 3], [128; 3], 21.0), [0; 3]);
    }
}
