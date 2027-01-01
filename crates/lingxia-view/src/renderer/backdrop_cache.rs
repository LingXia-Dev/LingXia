//! A backdrop's filtered image, reused across frames while what lies beneath it and its filter
//! stay the same: a caret blink or a spinner above the glass composites the cached image instead
//! of capturing and blurring again.

use crate::scene::{
    composite::{Flattened, Layer, Plan, Step},
    node::ClipSnapshot,
    paint::Paint,
};
use std::{collections::VecDeque, sync::Arc};

/// Everything a filtered backdrop's pixels depend on.
#[derive(Clone)]
pub(crate) struct BackdropKey {
    /// Flattening changes the pixels beneath even with identical commands.
    flattened: Option<Arc<Flattened>>,
    pub size: [u16; 2],
    pub scale: f32,
    /// The page's background, which no command draws.
    pub canvas: [u8; 4],
    // Only the light on an earlier surface can change this capture.
    light: Option<[f32; 2]>,
    glow: Option<[f32; 4]>,
    /// The sources of the images drawn beneath and the pixel buffers they resolved to.
    pub images: Vec<(String, usize)>,
    /// Every command before the backdrop: the content beneath it and the groups it sits in,
    /// with a transform only where one places them. Scrolling under the glass changes these.
    pub beneath: Beneath,
    /// Each layer video's picture size beneath once its layer shows a frame: that clears its box.
    pub layers: Vec<Option<[u16; 2]>>,
    /// The frames each player beneath has bound: a live canvas or video changes every one.
    pub frames: Vec<u64>,
    /// With a web view beneath, which ones were ready and whether their pictures stand in: a hole
    /// is cut only for a ready one, which its command does not say.
    web: Option<(Option<u64>, bool)>,
    pub clip: ClipSnapshot,
    pub blur: f32,
    pub saturation: f32,
    pub luma_clamp: [f32; 2],
    pub filter_scale: f32,
}

/// The first `len` of a frame's commands, which every backdrop of the frame shares: one copy
/// of the page for each glass on it would cost more than the glass.
#[derive(Clone, Default)]
pub(crate) struct Beneath {
    page: Arc<Vec<Paint>>,
    len: usize,
}

impl std::ops::Deref for Beneath {
    type Target = [Paint];
    fn deref(&self) -> &[Paint] {
        &self.page[..self.len]
    }
}

impl PartialEq for Beneath {
    fn eq(&self, other: &Self) -> bool {
        self.len == other.len && (Arc::ptr_eq(&self.page, &other.page) || **self == **other)
    }
}

impl PartialEq for BackdropKey {
    /// The commands last: they are the page, and the rest tells most backdrops apart.
    fn eq(&self, other: &Self) -> bool {
        self.same_backdrop(other)
            && self.light == other.light
            && self.glow == other.glow
            && self.layers == other.layers
            && self.frames == other.frames
            && self.web == other.web
            && self.images == other.images
            && self.beneath == other.beneath
    }
}

impl BackdropKey {
    /// The same filter over the same box, whatever lies beneath.
    fn same_backdrop(&self, other: &Self) -> bool {
        self.size == other.size
            && self.scale == other.scale
            && self.canvas == other.canvas
            && self.clip == other.clip
            && self.blur == other.blur
            && self.saturation == other.saturation
            && self.luma_clamp == other.luma_clamp
            && self.filter_scale == other.filter_scale
            && self.flattened == other.flattened
    }
}

/// The key of each backdrop `plan` filters, in the order it filters them.
pub(crate) fn keys(
    plan: &Plan,
    display: &crate::DisplayList,
    include_glass: bool,
) -> VecDeque<BackdropKey> {
    let (pointer, press) = (display.glass_light_pos, display.glass_press_glow);
    let (width, height) = plan.dimensions();
    let mut lit = Vec::<[f32; 4]>::new();
    // Up to the last backdrop filtered: what is drawn after it changes no key.
    let end = plan
        .steps()
        .iter()
        .filter_map(|step| match step {
            Step::Push(Layer::Backdrop { paint, .. }) => Some(*paint),
            Step::Push(Layer::LiquidGlass { paint, .. }) if include_glass => Some(*paint),
            _ => None,
        })
        .max();
    let Some(end) = end else {
        return VecDeque::new();
    };
    let flattened =
        (plan.flattened_layers().len() != 0).then(|| Arc::new(plan.flattened_layers().clone()));
    let page = Page::new(&display.commands[..end.min(display.commands.len())]);
    plan.steps()
        .iter()
        .filter_map(|step| {
            let (clip, blur, saturation_amt, luma_clamp, paint) = match step {
                Step::Push(Layer::Backdrop {
                    clip,
                    blur,
                    saturation,
                    paint,
                    ..
                }) => (
                    *clip,
                    *blur,
                    saturation.amount(),
                    saturation.luma_clamp(),
                    *paint,
                ),
                Step::Push(Layer::LiquidGlass {
                    shapes,
                    material,
                    paint,
                    ..
                }) if include_glass => {
                    // A resize can pass through zero. The compositor still consumes
                    // this slot before skipping the empty surface.
                    let bounds = crate::scene::glass::union_bounds(shapes).unwrap_or_default();
                    let clip = ClipSnapshot {
                        bounds,
                        radius: 0.0,
                        radii: None,
                        transform: None,
                    };
                    (
                        clip,
                        material.blur_radius,
                        material.saturation,
                        [0.0, 1.0],
                        *paint,
                    )
                }
                _ => return None,
            };
            let glass = match step {
                Step::Push(Layer::LiquidGlass { material, .. }) => Some(material),
                _ => None,
            };
            let margin = glass.map_or(0.0, |m| f32::from(m.refraction_margin()));
            let [x, y, w, h] = clip.extent();
            let overlaps_lit = lit.iter().any(|&[a, b, c, d]| {
                a < x + w + margin && b < y + h + margin && a + c > x - margin && b + d > y - margin
            });
            if let Some(m) = glass
                && m.interactive
                && m.mode == crate::scene::glass::GlassTier::Liquid
            {
                let close = |p| crate::scene::glass::near([x, y, w, h], p, m.pixel_scale);
                if pointer.is_some_and(close) || press.is_some_and(|[px, py, ..]| close([px, py])) {
                    let pad = margin;
                    lit.push([x - pad, y - pad, w + 2.0 * pad, h + 2.0 * pad]);
                }
            }
            let beneath = page.beneath(paint);
            let media = page.media(&beneath);
            let web = (display.draws_webview()
                && (media.clone()).any(|paint| matches!(paint, Paint::WebHole { .. })))
            .then_some((display.web_epoch, display.web_pictures));
            Some(BackdropKey {
                flattened: flattened.clone(),
                size: [width, height],
                scale: display.scale,
                canvas: display.canvas,
                light: pointer.filter(|_| overlaps_lit),
                glow: press.filter(|_| overlaps_lit),
                images: {
                    #[allow(unused_mut)]
                    let mut images = images(media.clone(), display);
                    #[cfg(feature = "gpu")]
                    images.extend(display.underlay.as_ref().map(|under| under.key()));
                    images
                },
                web,
                layers: media
                    .clone()
                    .filter_map(|paint| match paint {
                        Paint::Video { player, .. } => {
                            Some(crate::renderer::video::layer_size(player))
                        }
                        _ => None,
                    })
                    .collect(),
                frames: media
                    .filter_map(|paint| match paint {
                        Paint::Video { player, .. } => Some(crate::renderer::video::frames(player)),
                        _ => None,
                    })
                    .collect(),
                beneath,
                clip,
                blur,
                saturation: saturation_amt,
                luma_clamp,
                filter_scale: crate::scene::backdrop_region::filter_scale(blur),
            })
        })
        .collect()
}

/// `commands` with each transform only where a later paint first draws or clips under it: a node
/// animating sets its own and restores its parent's, which moves no pixel beneath a backdrop.
struct Page {
    commands: Arc<Vec<Paint>>,
    /// How many of `commands` come from before each of the page's own.
    before: Vec<usize>,
    /// Where `commands` draws something whose pixels change on their own.
    media: Vec<usize>,
}

impl Page {
    fn new(commands: &[Paint]) -> Self {
        let mut before = Vec::with_capacity(commands.len());
        let commands = placed(commands, |len| before.push(len));
        let media = commands
            .iter()
            .enumerate()
            .filter(|(_, paint)| {
                matches!(
                    paint,
                    Paint::Image { .. }
                        | Paint::WebHole { .. }
                        | Paint::Video { .. }
                        | Paint::Canvas { .. }
                )
            })
            .map(|(at, _)| at)
            .collect();
        Self {
            commands: Arc::new(commands),
            before,
            media,
        }
    }

    /// What is drawn before the page's command `paint`.
    fn beneath(&self, paint: usize) -> Beneath {
        Beneath {
            page: Arc::clone(&self.commands),
            len: self
                .before
                .get(paint)
                .copied()
                .unwrap_or(self.commands.len()),
        }
    }

    fn media(&self, beneath: &Beneath) -> impl Iterator<Item = &Paint> + Clone {
        let end = self.media.partition_point(|&at| at < beneath.len);
        self.media[..end].iter().map(|&at| &self.commands[at])
    }
}

/// `commands` as [`Page`] keeps them, saying before each how many it has kept.
fn placed(commands: &[Paint], mut kept: impl FnMut(usize)) -> Vec<Paint> {
    let mut placed = kurbo::Affine::IDENTITY;
    let mut set = placed;
    let mut beneath = Vec::with_capacity(commands.len());
    for paint in commands {
        kept(beneath.len());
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

/// The images `media` draws, each with its pixel buffer (0 while unloaded): an image changing
/// elsewhere on the page keeps the backdrop. A canvas names its images by index, so with one
/// beneath every image counts.
fn images<'a>(
    media: impl Iterator<Item = &'a Paint> + Clone,
    display: &crate::DisplayList,
) -> Vec<(String, usize)> {
    let pixels = |src: &String| {
        display
            .images
            .get(src)
            .map_or(0, |image| std::sync::Arc::as_ptr(image.pixels()) as usize)
    };
    let mut images: Vec<(String, usize)> = if media
        .clone()
        .any(|paint| matches!(paint, Paint::Canvas { .. }))
    {
        display
            .images
            .keys()
            .map(|src| (src.clone(), pixels(src)))
            .collect()
    } else {
        media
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

    /// Tiny filtered textures can fit hundreds of old animation frames in the byte
    /// budget. Each lookup compares their paint prefixes. Keep room for alternating
    /// states, but bound that scan by the number of filters in the current frame.
    #[cfg(feature = "gpu")]
    pub(crate) fn finish_gpu_frame(&mut self, filters: usize) {
        while self.entries.len() > filters * 2 {
            self.evict_oldest();
        }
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
        flattened: None,
        size: [index, 0],
        scale: 1.0,
        canvas: [255; 4],
        light: None,
        glow: None,
        images: Vec::new(),
        beneath: Beneath::default(),
        layers: Vec::new(),
        frames: Vec::new(),
        web: None,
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

    fn whole(paints: Vec<Paint>) -> Beneath {
        Beneath {
            len: paints.len(),
            page: Arc::new(paints),
        }
    }

    /// Every backdrop's share of the page is what filtering its own prefix alone gives.
    #[test]
    fn backdrops_share_one_copy_of_the_page() {
        let module = crate::session::tests::source(
            "function render(){return h('view',{style:{width:200,height:200}},...[0,1,2,3].map(i=>h('view',{style:{width:60,height:40,translate:[i*3,0],backdropFilter:'blur(12px)'}},h('text',{},'row '+i))))}",
        );
        let mut page = crate::ViewSession::new(&module).unwrap();
        let list = page.layout(200, 200, 1.0).unwrap();
        let plan = list.composition_plan().unwrap();
        let keys = keys(&plan, &list, false);
        let at: Vec<usize> = (0..list.commands.len())
            .filter(|&at| matches!(list.commands[at], Paint::Backdrop { .. }))
            .collect();
        assert_eq!((keys.len(), at.len()), (4, 4));
        for (key, at) in keys.iter().zip(at) {
            assert!(Arc::ptr_eq(&key.beneath.page, &keys[0].beneath.page));
            assert!(*key.beneath == *placed(&list.commands[..at], |_| ()));
        }
    }

    #[test]
    fn a_surviving_backdrop_is_reused_only_with_the_same_flattened_groups() {
        let list = crate::session::tests::large_display(7680, 4320);
        let plan = list.composition_plan().unwrap();
        let frame = [0, 0, 7680, 4320];
        let card = [0, 0, 32, 32];
        let fitted = |a, b| {
            let mut steps = vec![
                Step::Push(Layer::Opacity(0.5)),
                Step::Pop,
                Step::Push(Layer::Opacity(0.5)),
                Step::Pop,
            ];
            steps.extend_from_slice(plan.steps());
            let mut boxes = vec![a, b];
            boxes.extend_from_slice(plan.extents());
            let plan = Plan::bounded(7680, 4320, list.commands.len() + 1, steps, boxes).unwrap();
            let (plan, lost) = plan.within(crate::scene::composite::plan_budget(7680, 4320));
            assert_eq!(lost, 1);
            keys(&plan, &list, false)
        };
        let mut cache = BackdropCache::default();
        cache.insert(fitted(frame, card).pop_front().unwrap(), 7, 4, 64);
        assert_eq!(cache.get(&fitted(frame, card)[0]), Some(7));
        let changed = fitted(card, frame);
        cache.carry(&changed, |_| true);
        assert_eq!(cache.get(&changed[0]), None);
    }

    #[test]
    fn a_web_view_getting_ready_makes_the_glass_over_it_anew() {
        let module = crate::session::tests::source(
            "function render(){return h('view',{style:{width:200,height:200}},h('webview',{id:'w','aria-label':'W',src:'https://example.com/',style:{width:200,height:100}}),h('view',{style:{position:'absolute',width:60,height:40,backdropFilter:'blur(12px)'}}))}",
        );
        let mut page = crate::ViewSession::new(&module).unwrap();
        let mut list = page.layout(200, 200, 1.0).unwrap();
        let plan = list.composition_plan().unwrap();
        let before = keys(&plan, &list, false);
        assert_eq!(before.len(), 1);
        assert!(before == keys(&plan, &list, false));
        list.web_epoch = list.web_epoch.map(|epoch| epoch + 1);
        assert!(before != keys(&plan, &list, false));
    }

    fn key() -> BackdropKey {
        BackdropKey {
            flattened: None,
            size: [1084, 2412],
            scale: 3.0,
            canvas: [255; 4],
            light: None,
            glow: None,
            images: Vec::new(),
            beneath: whole(vec![Paint::PopClip]),
            layers: vec![None],
            frames: vec![3],
            web: Some((Some(1), false)),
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
        let changes: [fn(&mut BackdropKey); 14] = [
            |k| k.canvas = [0, 0, 0, 255],
            |k| k.light = Some([10.0, 10.0]),
            |k| k.glow = Some([10.0, 10.0, 12.0, 0.2]),
            |k| k.beneath = whole(vec![Paint::PopClip, Paint::PopOpacity]),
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
            // A web view beneath is ready: its hole opens.
            |k| k.web = Some((Some(2), false)),
            // A capture draws its picture there.
            |k| k.web = Some((Some(1), true)),
        ];
        for change in changes {
            let mut changed = key();
            change(&mut changed);
            assert_eq!(cache.get(&changed), None);
        }
    }

    #[cfg(feature = "gpu")]
    #[test]
    fn moving_backdrops_keep_two_frames_of_layers_and_reuse_alternating_states() {
        let mut cache = BackdropCache::default();
        let layer = |frame: u64, index: u16| {
            let mut k = key();
            k.clip.bounds[0] += f32::from(index);
            k.frames = vec![frame];
            k
        };
        for frame in 0..300 {
            for i in 0..3 {
                let k = layer(frame, i);
                assert_eq!(cache.get(&k), None);
                cache.insert(k, (frame, i), 4, 1 << 20);
            }
            cache.finish_gpu_frame(3);
            assert!(cache.len() <= 6);
        }
        assert_eq!((cache.len(), cache.bytes()), (6, 24));
        assert_eq!(cache.get(&layer(297, 0)), None);
        for frame in [298, 299, 298] {
            for i in 0..3 {
                assert_eq!(cache.get(&layer(frame, i)), Some((frame, i)));
            }
            cache.finish_gpu_frame(3);
        }
        cache.finish_gpu_frame(1);
        assert_eq!((cache.len(), cache.bytes()), (2, 8));
        assert_eq!(cache.get(&layer(298, 2)), Some((298, 2)));
        cache.finish_gpu_frame(0);
        assert_eq!((cache.len(), cache.bytes()), (0, 0));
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
