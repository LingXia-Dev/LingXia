//! `ImageBitmap` pixels: straight-alpha RGBA8 in sRGB, from a decode, an `ImageData` or another
//! bitmap, under `createImageBitmap`'s crop, resize and orientation.
use super::image::{ImageError, MAX_DIMENSION, MAX_SOURCE_PIXELS};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// What a page's live bitmaps may hold.
pub(crate) const BUDGET: usize = 256 << 20;
/// Past this, a dev build says to close bitmaps after upload.
const WARN_AT: usize = 64 << 20;

pub(crate) struct Store {
    bitmaps: HashMap<u32, Arc<Bitmap>>,
    next: u32,
    bytes: usize,
    budget: usize,
    warned: bool,
    /// Pixels a 2D drawing holds, by token, as they were when drawn; pinned ones until released.
    holds: HashMap<u32, (SceneBitmap, bool)>,
    next_hold: u32,
    /// Each held bitmap's pixels as a picture, while the bitmap stays the one converted.
    pictures: HashMap<u32, (Arc<Bitmap>, SceneBitmap)>,
}

type SceneBitmap = super::image::Bitmap;

impl Default for Store {
    fn default() -> Self {
        Self {
            bitmaps: HashMap::new(),
            next: 0,
            bytes: 0,
            budget: BUDGET,
            warned: false,
            holds: HashMap::new(),
            next_hold: 0,
            pictures: HashMap::new(),
        }
    }
}

/// Shared with the page's WebGPU executors, which read pixels at a copy.
pub(crate) type Bitmaps = Arc<Mutex<Store>>;

impl Store {
    pub(crate) fn get(&self, id: u32) -> Option<Arc<Bitmap>> {
        self.bitmaps.get(&id).cloned()
    }

    pub(crate) fn bytes(&self) -> usize {
        self.bytes
    }

    /// The new bitmap's id, or `QuotaExceededError` past the budget.
    pub(crate) fn insert(&mut self, bitmap: Bitmap) -> Result<u32, String> {
        let bytes = bitmap.bytes();
        if self.bytes + bytes > self.budget {
            log::warn!(target: "lingxia_view", "VIEW_IMAGE: the page's ImageBitmaps would hold {} MiB, past their {} MiB budget; close() bitmaps after upload", (self.bytes + bytes) >> 20, self.budget >> 20);
            return Err(format!(
                "QuotaExceededError: the page's ImageBitmaps would pass their {} MiB budget; close() bitmaps after upload",
                self.budget >> 20
            ));
        }
        self.bytes += bytes;
        if self.bytes > WARN_AT && !self.warned && cfg!(any(test, feature = "dev")) {
            self.warned = true;
            log::warn!(target: "lingxia_view", "VIEW_IMAGE: live ImageBitmaps hold {} MiB; close() bitmaps after upload", self.bytes >> 20);
        }
        self.next += 1;
        self.bitmaps.insert(self.next, Arc::new(bitmap));
        Ok(self.next)
    }

    pub(crate) fn close(&mut self, id: u32) {
        self.pictures.remove(&id);
        if let Some(bitmap) = self.bitmaps.remove(&id) {
            self.bytes -= bitmap.bytes();
        }
    }

    /// Holds `id`'s pixels as they are now: later writes to it replace its `Arc`, never these.
    /// The token, or 0 when no such bitmap is open.
    pub(crate) fn hold(&mut self, id: u32, pinned: bool) -> u32 {
        let Some(bitmap) = self.bitmaps.get(&id) else {
            return 0;
        };
        let picture = match self.pictures.get(&id) {
            Some((converted, picture)) if Arc::ptr_eq(converted, bitmap) => picture.clone(),
            _ => {
                let picture = SceneBitmap::from_rgba(
                    bitmap.width as u16,
                    bitmap.height as u16,
                    &bitmap.pixels,
                );
                self.pictures
                    .insert(id, (Arc::clone(bitmap), picture.clone()));
                picture
            }
        };
        self.next_hold = self.next_hold.wrapping_add(1).max(1);
        self.holds.insert(self.next_hold, (picture, pinned));
        self.next_hold
    }

    /// An unpinned hold of what `token` holds, for one stream; 0 when `token` is gone.
    pub(crate) fn hold_again(&mut self, token: u32) -> u32 {
        let Some((picture, _)) = self.holds.get(&token) else {
            return 0;
        };
        let picture = picture.clone();
        self.next_hold = self.next_hold.wrapping_add(1).max(1);
        self.holds.insert(self.next_hold, (picture, false));
        self.next_hold
    }

    /// The pixels `token` holds; a stream takes an unpinned hold, so it is read once.
    pub(crate) fn held(&mut self, token: u32) -> Option<SceneBitmap> {
        match self.holds.get(&token)? {
            (picture, true) => Some(picture.clone()),
            (_, false) => self.holds.remove(&token).map(|(picture, _)| picture),
        }
    }

    pub(crate) fn release(&mut self, token: u32) {
        self.holds.remove(&token);
    }

    #[cfg(test)]
    pub(crate) fn holding(&self) -> usize {
        self.holds.len()
    }

    /// Replaces `id`'s pixels in place, checking the budget delta if the byte size changed.
    pub(crate) fn replace(&mut self, id: u32, bitmap: Bitmap) -> Result<(), String> {
        let old_bytes = self.bitmaps.get(&id).map_or(0, |b| b.bytes());
        let new_bytes = bitmap.bytes();
        let next_total = self.bytes - old_bytes + new_bytes;
        if next_total > self.budget {
            return Err(format!(
                "QuotaExceededError: the page's ImageBitmaps would pass their {} MiB budget; close() bitmaps after upload",
                self.budget >> 20
            ));
        }
        self.bytes = next_total;
        self.pictures.remove(&id);
        self.bitmaps.insert(id, Arc::new(bitmap));
        Ok(())
    }

    /// Moves `id`'s pixels to a fresh bitmap id without changing the total byte count.
    pub(crate) fn transfer(&mut self, id: u32) -> Option<(u32, u32, u32)> {
        let bitmap = self.bitmaps.remove(&id)?;
        self.pictures.remove(&id);
        let (width, height) = (bitmap.width, bitmap.height);
        self.next += 1;
        self.bitmaps.insert(self.next, bitmap);
        Some((self.next, width, height))
    }
}

#[derive(Debug)]
pub(crate) struct Bitmap {
    pub width: u32,
    pub height: u32,
    /// Straight alpha, so a `premultipliedAlpha: false` upload is lossless.
    pub pixels: Vec<u8>,
}

/// `createImageBitmap`'s options as the page normalized them.
#[derive(Clone, Debug, Default, PartialEq, serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct Shape {
    /// `sx, sy, sw, sh`, with a positive size; may reach past the source.
    pub crop: Option<[i64; 4]>,
    /// A side of 0 follows the other's aspect.
    pub resize: Option<[u32; 2]>,
    /// `pixelated`, `low`, `medium` or `high`.
    pub quality: Option<String>,
    pub flip_y: bool,
}

impl Bitmap {
    /// Decodes PNG, JPEG, WebP or a GIF's first frame, oriented; and whether its colour profile
    /// is one the decode ignored.
    pub fn decode(bytes: &[u8]) -> Result<(Bitmap, bool), ImageError> {
        let (decoded, profiled) = super::image::decode_raster(bytes)?;
        let rgba = decoded.into_rgba8();
        let (width, height) = rgba.dimensions();
        Ok((
            Bitmap {
                width,
                height,
                pixels: rgba.into_raw(),
            },
            profiled,
        ))
    }

    pub fn bytes(&self) -> usize {
        self.pixels.len()
    }

    /// The bitmap `shape` makes of this one.
    pub fn shaped(&self, shape: &Shape) -> Result<Bitmap, String> {
        let [sx, sy, sw, sh] =
            shape
                .crop
                .unwrap_or([0, 0, i64::from(self.width), i64::from(self.height)]);
        let (cw, ch) = (fit(sw)?, fit(sh)?);
        // A side of 0 follows the other's aspect, rounded up.
        let aspect = |side: u32, by: u32, of: u32| {
            (u64::from(side) * u64::from(by)).div_ceil(u64::from(of)) as u32
        };
        let (width, height) = match shape.resize {
            Some([0, 0]) | None => (cw, ch),
            Some([w, 0]) => (w, aspect(ch, w, cw)),
            Some([0, h]) => (aspect(cw, h, ch), h),
            Some([w, h]) => (w, h),
        };
        check(width, height)?;
        let mut out = image::RgbaImage::new(cw, ch);
        // Source pixels outside the crop's overlap stay transparent black.
        for y in 0..out.height() {
            let from_y = sy + i64::from(y);
            if from_y < 0 || from_y >= i64::from(self.height) {
                continue;
            }
            let x0 = sx.max(0);
            let x1 = (sx + sw).min(i64::from(self.width));
            if x0 >= x1 {
                continue;
            }
            let row = (from_y as usize * self.width as usize) * 4;
            let source = &self.pixels[row + x0 as usize * 4..row + x1 as usize * 4];
            let at = ((y as usize * out.width() as usize) + (x0 - sx) as usize) * 4;
            out.as_mut()[at..at + source.len()].copy_from_slice(source);
        }
        if (width, height) != out.dimensions() {
            use image::imageops::FilterType;
            let filter = match shape.quality.as_deref() {
                Some("pixelated") => FilterType::Nearest,
                Some("medium") => FilterType::CatmullRom,
                Some("high") => FilterType::Lanczos3,
                _ => FilterType::Triangle,
            };
            out = image::imageops::resize(&out, width, height, filter);
        }
        if shape.flip_y {
            image::imageops::flip_vertical_in_place(&mut out);
        }
        Ok(Bitmap {
            width,
            height,
            pixels: out.into_raw(),
        })
    }
}

/// A bitmap of `width` × `height` straight RGBA8 pixels, as an `ImageData` holds them.
pub(crate) fn from_pixels(width: u32, height: u32, pixels: Vec<u8>) -> Result<Bitmap, String> {
    check(width, height)?;
    if pixels.len() != width as usize * height as usize * 4 {
        return Err("the pixels do not match the size".into());
    }
    Ok(Bitmap {
        width,
        height,
        pixels,
    })
}

fn fit(side: i64) -> Result<u32, String> {
    u32::try_from(side)
        .ok()
        .filter(|side| *side > 0)
        .ok_or_else(|| format!("{side} is not a bitmap side"))
}

/// The per-image limit: a side of at most 4096 px and at most 12 megapixels.
pub(crate) fn check(width: u32, height: u32) -> Result<(), String> {
    if width == 0
        || height == 0
        || width > MAX_DIMENSION
        || height > MAX_DIMENSION
        || u64::from(width) * u64::from(height) > MAX_SOURCE_PIXELS
    {
        return Err(format!(
            "an ImageBitmap of {width}×{height} is past the limit of {MAX_DIMENSION} px a side and {MAX_SOURCE_PIXELS} pixels"
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn two_by_two() -> Bitmap {
        // Red, green / blue, half-transparent white.
        from_pixels(
            2,
            2,
            vec![
                255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 128,
            ],
        )
        .unwrap()
    }

    #[test]
    fn a_crop_past_the_source_is_transparent_there_and_flips_on_request() {
        let shape = Shape {
            crop: Some([1, 0, 2, 2]),
            flip_y: true,
            ..Shape::default()
        };
        let out = two_by_two().shaped(&shape).unwrap();
        assert_eq!((out.width, out.height), (2, 2));
        // Flipped: the bottom row first; the column past the source stays clear.
        assert_eq!(
            out.pixels,
            vec![255, 255, 255, 128, 0, 0, 0, 0, 0, 255, 0, 255, 0, 0, 0, 0]
        );
    }

    #[test]
    fn a_pixelated_resize_repeats_pixels_and_keeps_straight_alpha() {
        let shape = Shape {
            resize: Some([4, 4]),
            quality: Some("pixelated".into()),
            ..Shape::default()
        };
        let out = two_by_two().shaped(&shape).unwrap();
        assert_eq!((out.width, out.height), (4, 4));
        assert_eq!(&out.pixels[(3 * 4 + 3) * 4..], &[255, 255, 255, 128]);
    }

    #[test]
    fn a_one_sided_resize_keeps_the_aspect() {
        let shape = Shape {
            crop: Some([0, 0, 2, 1]),
            resize: Some([5, 0]),
            ..Shape::default()
        };
        let out = two_by_two().shaped(&shape).unwrap();
        assert_eq!((out.width, out.height), (5, 3));
    }

    #[test]
    fn the_budget_refuses_a_bitmap_past_it_and_close_gives_its_bytes_back() {
        let mut store = Store {
            budget: 32,
            ..Store::default()
        };
        let first = store.insert(two_by_two()).unwrap();
        store.insert(two_by_two()).unwrap();
        assert!(
            store
                .insert(two_by_two())
                .unwrap_err()
                .starts_with("QuotaExceededError:")
        );
        store.close(first);
        assert_eq!(store.bytes(), 16);
        assert!(store.insert(two_by_two()).is_ok());
    }

    #[test]
    fn sizes_past_the_per_image_limit_are_refused() {
        let shape = Shape {
            resize: Some([4097, 1]),
            ..Shape::default()
        };
        assert!(two_by_two().shaped(&shape).unwrap_err().contains("4096"));
        assert!(from_pixels(1, 1, vec![0; 3]).is_err());
    }
}
