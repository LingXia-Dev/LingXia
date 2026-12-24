//! Sixel pictures: `DCS … q` and six rows of pixels in each character.

/// RGBA, transparent where nothing was drawn.
#[derive(Debug, PartialEq, Eq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

const MAX_COLORS: usize = 1024;

/// The first colors of a VT340, in percent.
const FIRST_COLORS: [[u32; 3]; 16] = [
    [0, 0, 0],
    [20, 20, 80],
    [80, 13, 13],
    [20, 80, 20],
    [80, 20, 80],
    [20, 80, 80],
    [80, 80, 20],
    [53, 53, 53],
    [26, 26, 26],
    [33, 33, 60],
    [60, 26, 26],
    [33, 60, 33],
    [60, 33, 60],
    [33, 60, 60],
    [60, 60, 33],
    [80, 80, 80],
];

/// Whether the body of a DCS starts as a picture does, so far as there is of it.
pub fn starts(body: &[u8]) -> bool {
    body.iter()
        .find(|byte| !matches!(byte, b'0'..=b'9' | b';'))
        .is_some_and(|byte| *byte == b'q')
}

/// Decodes the body of a DCS. `None` if there is no picture, or one of more than `max_side` pixels
/// a side or `max_pixels` in all.
pub fn decode(body: &[u8], max_side: u32, max_pixels: usize) -> Option<Picture> {
    let data = &body[body.iter().position(|byte| *byte == b'q')? + 1..];
    let mut colors: Vec<[u8; 4]> = FIRST_COLORS.iter().map(|rgb| percent(*rgb)).collect();
    // Rows are as long as what was drawn in them.
    let mut rows: Vec<Vec<[u8; 4]>> = Vec::new();
    let mut total = 0;
    let mut color = percent([80, 80, 80]);
    let (mut x, mut band) = (0_usize, 0_usize);
    let mut size = (0_u32, 0_u32);
    let mut repeat = 1_usize;
    let mut index = 0;
    while let Some(&byte) = data.get(index) {
        index += 1;
        match byte {
            b'"' => {
                let given = numbers(data, &mut index);
                size = (
                    given.get(2).copied().unwrap_or(0),
                    given.get(3).copied().unwrap_or(0),
                );
            }
            b'#' => {
                let given = numbers(data, &mut index);
                let number = given.first().copied().unwrap_or(0) as usize % MAX_COLORS;
                if colors.len() <= number {
                    colors.resize(number + 1, percent([0; 3]));
                }
                if let [_, space, a, b, c, ..] = given[..] {
                    colors[number] = match space {
                        1 => from_hls(a, b, c),
                        _ => percent([a, b, c]),
                    };
                }
                color = colors[number];
            }
            b'!' => {
                let given = numbers(data, &mut index);
                repeat = given.first().copied().unwrap_or(1).max(1) as usize;
                continue;
            }
            b'$' => x = 0,
            b'-' => {
                x = 0;
                band += 1;
            }
            b'?'..=b'~' => {
                let bits = byte - b'?';
                let end = x.saturating_add(repeat);
                if bits != 0 {
                    if end > max_side as usize || (band + 1) * 6 > max_side as usize + 5 {
                        return None;
                    }
                    for bit in (0..6).filter(|bit| bits & 1 << bit != 0) {
                        let y = band * 6 + bit;
                        if rows.len() <= y {
                            rows.resize_with(y + 1, Vec::new);
                        }
                        let row = &mut rows[y];
                        if row.len() < end {
                            total += end - row.len();
                            if total > max_pixels {
                                return None;
                            }
                            row.resize(end, [0; 4]);
                        }
                        row[x..end].fill(color);
                    }
                }
                x = end;
            }
            _ => continue,
        }
        repeat = 1;
    }
    let drawn = rows.iter().map(Vec::len).max().unwrap_or(0) as u32;
    let width = drawn.max(size.0.min(max_side));
    let height = (rows.len() as u32).max(size.1.min(max_side));
    if width == 0 || height == 0 || width as usize * height as usize > max_pixels {
        return None;
    }
    let mut pixels = vec![0; width as usize * height as usize * 4];
    for (row, line) in rows.iter().zip(pixels.chunks_exact_mut(width as usize * 4)) {
        line[..row.len() * 4].copy_from_slice(row.as_flattened());
    }
    Some(Picture {
        width,
        height,
        pixels,
    })
}

/// The numbers from `index` on, which goes to what follows them.
fn numbers(data: &[u8], index: &mut usize) -> Vec<u32> {
    const MOST: usize = 8;

    let mut given = vec![0_u32];
    while let Some(&byte) = data.get(*index) {
        match byte {
            b'0'..=b'9' => {
                if let Some(last) = given.last_mut() {
                    *last = last
                        .saturating_mul(10)
                        .saturating_add(u32::from(byte - b'0'));
                }
            }
            b';' if given.len() < MOST => given.push(0),
            b';' => {}
            _ => break,
        }
        *index += 1;
    }
    given
}

fn percent(rgb: [u32; 3]) -> [u8; 4] {
    let [r, g, b] = rgb.map(|part| ((part.min(100) * 255 + 50) / 100) as u8);
    [r, g, b, 255]
}

/// Hue starts at blue.
fn from_hls(hue: u32, lightness: u32, saturation: u32) -> [u8; 4] {
    let hue = ((hue % 360 + 240) % 360) as f32 / 60.0;
    let lightness = lightness.min(100) as f32 / 100.0;
    let saturation = saturation.min(100) as f32 / 100.0;
    let chroma = (1.0 - (2.0 * lightness - 1.0).abs()) * saturation;
    let second = chroma * (1.0 - (hue % 2.0 - 1.0).abs());
    let least = lightness - chroma / 2.0;
    let (r, g, b) = match hue as u32 {
        0 => (chroma, second, 0.0),
        1 => (second, chroma, 0.0),
        2 => (0.0, chroma, second),
        3 => (0.0, second, chroma),
        4 => (second, 0.0, chroma),
        _ => (chroma, 0.0, second),
    };
    let [r, g, b] = [r, g, b].map(|part| ((part + least) * 255.0).round() as u8);
    [r, g, b, 255]
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: [u8; 4] = [255, 0, 0, 255];
    const BLUE: [u8; 4] = [0, 0, 255, 255];
    const NONE: [u8; 4] = [0; 4];

    fn picture(body: &str) -> Option<(u32, u32, Vec<[u8; 4]>)> {
        decode(body.as_bytes(), 100, 5000).map(|picture| {
            let (pixels, _) = picture.pixels.as_chunks::<4>();
            (picture.width, picture.height, pixels.to_vec())
        })
    }

    #[test]
    fn pictures_are_drawn_in_bands_of_six_rows() {
        // Two columns of the top row red, then blue over the second in the row below.
        assert_eq!(
            picture("0;1q#1;2;100;0;0!2@$#2;2;0;0;100?A"),
            Some((2, 2, vec![RED, RED, NONE, BLUE]))
        );
        let (width, height, pixels) = picture("q#1;2;100;0;0~-@").unwrap();
        assert_eq!((width, height), (1, 7));
        assert!(pixels.iter().all(|pixel| *pixel == RED));
    }

    #[test]
    fn the_size_given_adds_room_and_hues_start_at_blue() {
        assert_eq!(
            picture("q\"1;1;2;2#1;1;0;50;100@"),
            Some((2, 2, vec![BLUE, NONE, NONE, NONE]))
        );
        assert_eq!(picture("q#1;1;120;50;100@").unwrap().2, [RED]);
    }

    #[test]
    fn pictures_too_large_or_empty_are_refused() {
        assert_eq!(picture("q"), None);
        assert_eq!(picture("q!4000000000~"), None);
        assert_eq!(picture(&format!("q{}~", "-".repeat(50))), None);
        assert_eq!(
            picture("q!100~-!100~-!100~-!100~-!100~-!100~-!100~-!100~-!100~"),
            None
        );
    }

    #[test]
    fn questions_are_no_pictures() {
        assert!(starts(b"0;1;q"));
        assert!(starts(b"q"));
        assert!(!starts(b"$q"));
        assert!(!starts(b"+q"));
        assert!(!starts(b"0;1"));
    }
}
