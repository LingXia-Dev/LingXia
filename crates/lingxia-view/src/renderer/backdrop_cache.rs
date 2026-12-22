//! A backdrop's filtered image, reused across frames while what lies beneath it and its filter
//! stay the same: a caret blink or a spinner above the glass composites the cached image instead
//! of capturing and blurring again.

use crate::scene::{
    composite::{Layer, Plan, Step},
    node::ClipSnapshot,
    paint::Paint,
};
use std::collections::VecDeque;

/// Everything a filtered backdrop's pixels depend on.
#[derive(Clone, PartialEq)]
pub(crate) struct BackdropKey {
    pub size: [u16; 2],
    pub scale: f32,
    /// The sources of the images drawn beneath and the pixel buffers they resolved to.
    pub images: Vec<(String, usize)>,
    /// Every command before the backdrop: the content beneath it and the groups it sits in,
    /// with a transform only where one places them. Scrolling under the glass changes these.
    pub beneath: Vec<Paint>,
    /// Each layer video's picture size beneath once its layer shows a frame: that clears its box.
    pub layers: Vec<Option<[u16; 2]>>,
    /// The frames each player beneath has bound: a live canvas or video changes every one.
    pub frames: Vec<u64>,
    pub clip: ClipSnapshot,
    pub blur: f32,
    pub saturation: f32,
    pub luma_clamp: [f32; 2],
    pub filter_scale: f32,
}

impl BackdropKey {
    /// The same filter over the same box, whatever lies beneath.
    fn same_backdrop(&self, other: &Self) -> bool {
        self.size == other.size
            && self.scale == other.scale
            && self.clip == other.clip
            && self.blur == other.blur
            && self.saturation == other.saturation
            && self.luma_clamp == other.luma_clamp
            && self.filter_scale == other.filter_scale
    }
}

/// The key of each backdrop `plan` filters, in the order it filters them.
pub(crate) fn keys(plan: &Plan, display: &crate::DisplayList) -> VecDeque<BackdropKey> {
    let (width, height) = plan.dimensions();
    plan.steps()
        .iter()
        .filter_map(|step| {
            let Step::Push(Layer::Backdrop {
                clip,
                blur,
                saturation,
                paint,
                ..
            }) = step
            else {
                return None;
            };
            let beneath = beneath(&display.commands[..(*paint).min(display.commands.len())]);
            Some(BackdropKey {
                size: [width, height],
                scale: display.scale,
                images: images(&beneath, display),
                layers: beneath
                    .iter()
                    .filter_map(|paint| match paint {
                        Paint::Video { player, .. } => {
                            Some(crate::renderer::video::layer_size(player))
                        }
                        _ => None,
                    })
                    .collect(),
                frames: beneath
                    .iter()
                    .filter_map(|paint| match paint {
                        Paint::Video { player, .. } => Some(crate::renderer::video::frames(player)),
                        _ => None,
                    })
                    .collect(),
                beneath,
                clip: *clip,
                blur: *blur,
                saturation: saturation.amount(),
                luma_clamp: saturation.luma_clamp(),
                filter_scale: crate::scene::backdrop_region::filter_scale(*blur),
            })
        })
        .collect()
}

/// `commands` with each transform only where a later paint first draws or clips under it: a node
/// animating sets its own and restores its parent's, which moves no pixel beneath a backdrop.
fn beneath(commands: &[Paint]) -> Vec<Paint> {
    let mut placed = kurbo::Affine::IDENTITY;
    let mut set = placed;
    let mut beneath = Vec::with_capacity(commands.len());
    for paint in commands {
        if let Paint::Transform(matrix) = paint {
            set = *matrix;
            continue;
        }
        let pops = matches!(
            paint,
            Paint::PopClip
                | Paint::PopOpacity
                | Paint::PopBackdrop
                | Paint::PopMask(_)
                | Paint::PopBlur
        );
        if set != placed && !pops {
            placed = set;
            beneath.push(Paint::Transform(set));
        }
        beneath.push(paint.clone());
    }
    beneath
}

/// The images `beneath` draws, each with its pixel buffer (0 while unloaded): an image changing
/// elsewhere on the page keeps the backdrop. A canvas names its images by index, so with one
/// beneath every image counts.
fn images(beneath: &[Paint], display: &crate::DisplayList) -> Vec<(String, usize)> {
    let pixels = |src: &String| {
        display
            .images
            .get(src)
            .map_or(0, |image| std::sync::Arc::as_ptr(image.pixels()) as usize)
    };
    let mut images: Vec<(String, usize)> = if beneath
        .iter()
        .any(|paint| matches!(paint, Paint::Canvas { .. }))
    {
        display
            .images
            .keys()
            .map(|src| (src.clone(), pixels(src)))
            .collect()
    } else {
        beneath
            .iter()
            .filter_map(|paint| match paint {
                Paint::Image { src, .. } => Some(src.clone()),
                Paint::WebHole { picture, .. } => Some(picture.clone()),
                Paint::Video { player, .. } => Some(crate::scene::webview::picture_src(player)),
                _ => None,
            })
            .map(|src| {
                let ptr = pixels(&src);
                (src, ptr)
            })
            .collect()
    };
    images.sort();
    images.dedup();
    images
}

/// Least-recently-used filtered images, bounded in bytes.
pub(crate) struct BackdropCache<T> {
    entries: VecDeque<(BackdropKey, T, u64)>,
    bytes: u64,
}

impl<T> Default for BackdropCache<T> {
    fn default() -> Self {
        Self {
            entries: VecDeque::new(),
            bytes: 0,
        }
    }
}

impl<T: Clone> BackdropCache<T> {
    #[cfg_attr(not(feature = "gpu"), allow(dead_code))]
    pub fn clear(&mut self) {
        self.entries.clear();
        self.bytes = 0;
    }

    #[cfg_attr(not(feature = "gpu"), allow(dead_code))]
    /// Drop the least recently used image; false when none is left.
    pub fn evict_oldest(&mut self) -> bool {
        let Some((.., bytes)) = self.entries.pop_front() else {
            return false;
        };
        self.bytes -= bytes;
        true
    }

    #[cfg_attr(not(feature = "gpu"), allow(dead_code))]
    pub fn bytes(&self) -> u64 {
        self.bytes
    }

    #[cfg_attr(not(feature = "gpu"), allow(dead_code))]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Moves an earlier frame's image to the key `keys` now give the same backdrop, wherever
    /// `spared` vouches nothing it reads changed: a change elsewhere beneath alters its key, not
    /// its pixels. The same backdrop is the one earlier image with its filter and clip.
    pub fn carry(&mut self, keys: &VecDeque<BackdropKey>, spared: impl Fn(&BackdropKey) -> bool) {
        for key in keys {
            if self.entries.iter().any(|(stored, ..)| stored == key) || !spared(key) {
                continue;
            }
            let mut earlier = self
                .entries
                .iter()
                .enumerate()
                .filter(|(_, (stored, ..))| !keys.contains(stored) && stored.same_backdrop(key))
                .map(|(index, _)| index);
            if let (Some(index), None) = (earlier.next(), earlier.next()) {
                self.entries[index].0 = key.clone();
            }
        }
    }

    /// Keeps only the images whose key `keep` holds.
    pub fn retain(&mut self, keep: impl Fn(&BackdropKey) -> bool) {
        let mut bytes = 0;
        self.entries.retain(|(key, _, size)| {
            let kept = keep(key);
            bytes += if kept { *size } else { 0 };
            kept
        });
        self.bytes = bytes;
    }

    /// The image filtered for `key`, now the most recently used.
    pub fn get(&mut self, key: &BackdropKey) -> Option<T> {
        let index = self.entries.iter().position(|(stored, ..)| stored == key)?;
        let entry = self.entries.remove(index)?;
        let value = entry.1.clone();
        self.entries.push_back(entry);
        Some(value)
    }

    /// Keep `value` for `key`, evicting the least recently used until `budget` holds.
    pub fn insert(&mut self, key: BackdropKey, value: T, bytes: u64, budget: u64) {
        if let Some(index) = self.entries.iter().position(|(stored, ..)| *stored == key) {
            let (.., old) = self.entries.remove(index).unwrap();
            self.bytes -= old;
        }
        if bytes > budget {
            return;
        }
        self.entries.push_back((key, value, bytes));
        self.bytes += bytes;
        while self.bytes > budget {
            let Some((.., evicted)) = self.entries.pop_front() else {
                break;
            };
            self.bytes -= evicted;
        }
    }
}

#[cfg(all(test, feature = "gpu"))]
pub(crate) fn test_key(index: u16) -> BackdropKey {
    BackdropKey {
        size: [index, 0],
        scale: 1.0,
        images: Vec::new(),
        beneath: Vec::new(),
        layers: Vec::new(),
        frames: Vec::new(),
        clip: ClipSnapshot {
            bounds: [0.0; 4],
            radius: 0.0,
            radii: None,
            transform: None,
        },
        blur: 0.0,
        saturation: 1.0,
        luma_clamp: [0.0, 1.0],
        filter_scale: 1.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key() -> BackdropKey {
        BackdropKey {
            size: [1084, 2412],
            scale: 3.0,
            images: Vec::new(),
            beneath: vec![Paint::PopClip],
            layers: vec![None],
            frames: vec![3],
            clip: ClipSnapshot {
                bounds: [40.0, 400.0, 1000.0, 1500.0],
                radius: 48.0,
                radii: None,
                transform: None,
            },
            blur: 72.0,
            saturation: 1.0,
            luma_clamp: [0.0, 1.0],
            filter_scale: 4.0,
        }
    }

    #[test]
    fn any_change_beneath_or_to_the_filter_misses() {
        let mut cache = BackdropCache::default();
        cache.insert(key(), 1, 10, 100);
        assert_eq!(cache.get(&key()), Some(1), "an unchanged backdrop hits");
        let changes: [fn(&mut BackdropKey); 9] = [
            |k| k.beneath.push(Paint::PopOpacity),
            |k| k.clip.bounds[1] = 380.0,
            |k| k.blur = 24.0,
            |k| k.saturation = 1.8,
            |k| k.filter_scale = 2.0,
            |k| k.size = [1084, 2400],
            |k| k.images.push(("cover.png".into(), 7)),
            // A layer video beneath shows its first frame.
            |k| k.layers[0] = Some([1280, 720]),
            // A player beneath binds its next frame.
            |k| k.frames[0] = 4,
        ];
        for change in changes {
            let mut changed = key();
            change(&mut changed);
            assert_eq!(cache.get(&changed), None);
        }
    }

    #[test]
    fn least_recently_used_images_leave_first_within_the_budget() {
        let mut cache = BackdropCache::default();
        let named = |n: f32| BackdropKey { blur: n, ..key() };
        cache.insert(named(1.0), 'a', 40, 100);
        cache.insert(named(2.0), 'b', 40, 100);
        assert_eq!(cache.get(&named(1.0)), Some('a'));
        cache.insert(named(3.0), 'c', 40, 100);
        assert_eq!(cache.bytes(), 80);
        assert_eq!(cache.get(&named(2.0)), None, "b was used least recently");
        assert_eq!(cache.get(&named(1.0)), Some('a'));
        assert_eq!(cache.get(&named(3.0)), Some('c'));
        cache.insert(named(4.0), 'd', 200, 100);
        assert_eq!(
            cache.get(&named(4.0)),
            None,
            "an image over budget is not kept"
        );
        assert_eq!(cache.len(), 2);
        cache.insert(named(1.0), 'A', 40, 100);
        assert_eq!((cache.get(&named(1.0)), cache.bytes()), (Some('A'), 80));
    }
}
