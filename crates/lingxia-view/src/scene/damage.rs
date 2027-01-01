//! What changed on screen from one display list to the next: the box a renderer that keeps
//! its last frame redraws, instead of the whole frame.
//!
//! The lists are matched from both ends, paint by paint, each with the device box it reaches;
//! what is left in the middle of either is the damage. A group whose pixels depend on more
//! than the pixels under them (a backdrop reads what lies beneath it, a blur its neighbours)
//! is redrawn whole once the damage touches it, so no redrawn pixel reads a stale one. A
//! renderer that keeps filtered backdrops is spared that for a backdrop nothing beneath
//! changed: it places the kept one.
use super::display::DisplayList;
use super::paint::{Paint, checked_paint_transform, transformed_clip};
use kurbo::Affine;

/// Past this share of the frame, the frame is redrawn whole.
const PARTIAL_LIMIT: f32 = 0.6;

/// A device box `[x0, y0, x1, y1]`; empty when `x0 >= x1` or `y0 >= y1`.
type Box4 = [f32; 4];

const EMPTY: Box4 = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];

fn union(a: Box4, b: Box4) -> Box4 {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[2].max(b[2]),
        a[3].max(b[3]),
    ]
}

fn intersect(a: Box4, b: Box4) -> Box4 {
    [
        a[0].max(b[0]),
        a[1].max(b[1]),
        a[2].min(b[2]),
        a[3].min(b[3]),
    ]
}

fn is_empty(b: Box4) -> bool {
    !(b[0] < b[2] && b[1] < b[3])
}

fn overlaps(a: Box4, b: Box4) -> bool {
    !is_empty(intersect(a, b))
}

fn contains(outer: Box4, inner: Box4) -> bool {
    outer[0] <= inner[0] && outer[1] <= inner[1] && outer[2] >= inner[2] && outer[3] >= inner[3]
}

/// One command as the diff sees it: the paint and the device box it can change.
struct Step<'a> {
    paint: &'a Paint,
    reach: Box4,
    /// What places it: a paint with no box of its own moves with it unseen by `reach`.
    transform: Affine,
}

/// A group redrawn whole when touched: its box, and for a backdrop the step that opens it.
type Whole = (Box4, Option<usize>);

/// The steps of `list`, and its groups that are redrawn whole when touched.
fn steps(list: &DisplayList) -> Result<(Vec<Step<'_>>, Vec<Whole>), String> {
    let frame = [0.0, 0.0, f32::from(list.width), f32::from(list.height)];
    let device = |b: [f32; 4]| -> Box4 {
        let [x, y, w, h] = b.map(|v| v * list.scale);
        // A pixel of margin each side: antialiasing reaches past the box.
        [x - 2.0, y - 2.0, x + w + 2.0, y + h + 2.0]
    };
    let mut steps: Vec<Step> = Vec::with_capacity(list.commands.len());
    let mut whole = Vec::new();
    // Per open group: the step that opened it, its clip box, what it painted, and whether it
    // is redrawn whole and how far it spreads.
    struct Open {
        step: usize,
        clip: Box4,
        painted: Box4,
        whole: bool,
        spread: f32,
        hold: Box4,
    }
    let mut open: Vec<Open> = Vec::new();
    let clip_of = |open: &[Open]| open.last().map_or(frame, |o| o.clip);
    let mut transform = Affine::IDENTITY;
    for paint in &list.commands {
        let clip = clip_of(&open);
        let reach = match paint {
            // Sets what places the steps after it, which each carry it: an animated node's
            // transform, present only while it animates, shifts no step.
            Paint::Transform(matrix) => {
                transform = checked_paint_transform(*matrix)?;
                continue;
            }
            Paint::Clip(_)
            | Paint::Opacity { .. }
            | Paint::Mask { .. }
            | Paint::Backdrop { .. }
            | Paint::Blur { .. } => {
                let (inner, whole, spread, hold) = match paint {
                    Paint::Clip(c) => {
                        let [x, y, w, h] =
                            transformed_clip(*c, transform)?.scaled(list.scale).extent();
                        (intersect(clip, [x, y, x + w, y + h]), false, 0.0, EMPTY)
                    }
                    Paint::Backdrop { clip: c, glass, .. } => {
                        let [x, y, w, h] =
                            transformed_clip(*c, transform)?.scaled(list.scale).extent();
                        // The filter samples reduced pixels' centres, up to a reduction past
                        // the box.
                        let past = super::backdrop_region::MAX_SCALE
                            + 1.0
                            + glass
                                .as_ref()
                                .map_or(0.0, |m| m.paint_margin(list.scale, transform));
                        (
                            clip,
                            true,
                            0.0,
                            [x - past, y - past, x + w + past, y + h + past],
                        )
                    }
                    Paint::Blur { radius, .. } => {
                        let [sx, _, _, sy, _, _] = transform.as_coeffs();
                        let by = 3.0 * radius * list.scale * ((sx * sy).abs().sqrt() as f32) + 2.0;
                        (clip, true, by, EMPTY)
                    }
                    _ => (clip, false, 0.0, EMPTY),
                };
                open.push(Open {
                    step: steps.len(),
                    clip: inner,
                    painted: EMPTY,
                    whole,
                    spread,
                    hold,
                });
                // Filled in when the group closes.
                EMPTY
            }
            Paint::PopClip
            | Paint::PopOpacity
            | Paint::PopBackdrop
            | Paint::PopMask(_)
            | Paint::PopBlur => {
                // Never shown: an unmatched list is redrawn whole.
                let Some(group) = open.pop() else {
                    return Err("mismatched display-list group".into());
                };
                let mut painted = union(group.painted, group.hold);
                if !is_empty(painted) && group.spread > 0.0 {
                    let by = group.spread;
                    painted = [
                        painted[0] - by,
                        painted[1] - by,
                        painted[2] + by,
                        painted[3] + by,
                    ];
                }
                let painted = intersect(painted, clip_of(&open));
                // A backdrop reads only under its own box, past a clip that cuts it off too; a
                // blur reads all it spreads over.
                let read = if is_empty(group.hold) || is_empty(painted) {
                    painted
                } else {
                    intersect(group.hold, frame)
                };
                if group.whole && !is_empty(read) {
                    let backdrop = (!is_empty(group.hold)).then_some(group.step);
                    whole.push((read, backdrop));
                }
                // A clip's own box bounds everything inside it; a changed clip redraws it all.
                let opened = match steps[group.step].paint {
                    Paint::Clip(_) => intersect(union(painted, group.clip), clip_of(&open)),
                    _ => painted,
                };
                steps[group.step].reach = opened;
                if let Some(parent) = open.last_mut() {
                    parent.painted = union(parent.painted, painted);
                }
                opened
            }
            _ => {
                let reach = match list.paint_box(paint, transform)? {
                    Some(Some(b)) => intersect(device(b), clip),
                    Some(None) => EMPTY,
                    None => clip,
                };
                if let Some(top) = open.last_mut() {
                    top.painted = union(top.painted, reach);
                }
                reach
            }
        };
        steps.push(Step {
            paint,
            reach,
            transform,
        });
    }
    Ok((steps, whole))
}

/// Most boxes a damage keeps apart: two far changes do not redraw all between them.
const MAX_BOXES: usize = 3;

/// Disjoint device boxes, snapped out to whole pixels. A box that overlaps another merges
/// with it; past [`MAX_BOXES`] the pair whose union grows least merges.
#[derive(Default)]
struct Region(Vec<Box4>);

impl Region {
    fn add(&mut self, b: Box4) {
        if is_empty(b) {
            return;
        }
        let mut merged = [b[0].floor(), b[1].floor(), b[2].ceil(), b[3].ceil()];
        while let Some(i) = self.0.iter().position(|r| overlaps(*r, merged)) {
            merged = union(self.0.swap_remove(i), merged);
        }
        if self.0.len() < MAX_BOXES {
            self.0.push(merged);
            return;
        }
        let area = |b: Box4| (b[2] - b[0]) * (b[3] - b[1]);
        let grow = |r: &Box4| area(union(*r, merged)) - area(*r);
        let best = (0..self.0.len())
            .min_by(|a, b| grow(&self.0[*a]).total_cmp(&grow(&self.0[*b])))
            .unwrap_or(0);
        let combined = union(self.0.swap_remove(best), merged);
        self.add(combined);
    }
}

impl DisplayList {
    #[cfg(feature = "gpu")]
    fn same_underlay(&self, previous: &DisplayList) -> bool {
        self.underlay == previous.underlay
    }

    #[cfg(not(feature = "gpu"))]
    fn same_underlay(&self, _: &DisplayList) -> bool {
        true
    }

    fn same_frame(&self, previous: &DisplayList) -> bool {
        (self.width, self.height, self.scale) == (previous.width, previous.height, previous.scale)
            && self.see_through == previous.see_through
            && self.same_underlay(previous)
            && self.canvas == previous.canvas
            && self.web_pictures == previous.web_pictures
            && self.web_epoch == previous.web_epoch
    }

    /// An image or web view picture whose pixels changed under the same key, and a player's
    /// frames, are not in the paints; `frames_kept` takes a player's paint as unchanged.
    fn same_step(
        &self,
        previous: &DisplayList,
        step: &Step,
        other: &Step,
        frames_kept: bool,
    ) -> bool {
        if step.reach != other.reach
            || step.transform != other.transform
            || step.paint != other.paint
        {
            return false;
        }
        let same = |key: &String| match (self.images.get(key), previous.images.get(key)) {
            (Some(a), Some(b)) => a.same_pixels(b),
            (None, None) => true,
            _ => false,
        };
        match step.paint {
            Paint::Backdrop { glass: Some(m), .. }
                if m.mode == super::glass::GlassTier::Liquid && m.interactive =>
            {
                let [x, y, r, b] = step.reach;
                let near = |p| super::glass::near([x, y, r - x, b - y], p, self.scale);
                self.glass_light_pos.filter(|p| near(*p))
                    == previous.glass_light_pos.filter(|p| near(*p))
                    && self.glass_press_glow.filter(|g| near([g[0], g[1]]))
                        == previous.glass_press_glow.filter(|g| near([g[0], g[1]]))
            }
            Paint::Image { src: key, .. } | Paint::WebHole { picture: key, .. } => same(key),
            // A canvas resolves the images it names when it is drawn.
            Paint::Canvas { drawing, .. } => drawing.0.image_sources().iter().all(same),
            Paint::Video { .. } => frames_kept,
            _ => true,
        }
    }

    /// The device boxes `[x0, y0, x1, y1]`, disjoint, that differ from `previous`'s frame,
    /// which a renderer keeping that frame redraws: none when nothing does, `None` when the
    /// whole frame must be. With `kept_backdrops`, a backdrop nothing beneath changed is not
    /// redrawn whole: the renderer places the one it filtered for `previous`.
    pub(crate) fn damage_since(
        &self,
        previous: &DisplayList,
        kept_backdrops: bool,
    ) -> Option<Vec<[u16; 4]>> {
        self.damage(previous, kept_backdrops, false)
            .map(|(boxes, _)| boxes)
    }

    /// [`Self::damage_since`] with the players' frames kept: what a renderer that draws them
    /// on its own redraws.
    #[cfg(feature = "gpu")]
    pub(crate) fn damage_but_frames(&self, previous: &DisplayList) -> Option<Vec<[u16; 4]>> {
        self.damage(previous, false, true).map(|(boxes, _)| boxes)
    }

    /// Also report an unchanged sequence of placed paints. Empty damage alone can
    /// hide an offscreen group that changes the composition budget.
    pub(crate) fn damage(
        &self,
        previous: &DisplayList,
        kept_backdrops: bool,
        frames_kept: bool,
    ) -> Option<(Vec<[u16; 4]>, bool)> {
        if !self.same_frame(previous) {
            return None;
        }
        let (new, new_whole) = steps(self).ok()?;
        let (old, old_whole) = steps(previous).ok()?;
        let unchanged =
            |step: &Step, other: &Step| self.same_step(previous, step, other, frames_kept);
        let prefix = new
            .iter()
            .zip(&old)
            .take_while(|(a, b)| unchanged(a, b))
            .count();
        if prefix == new.len() && prefix == old.len() {
            return Some((Vec::new(), true));
        }
        let suffix = new[prefix..]
            .iter()
            .rev()
            .zip(old[prefix..].iter().rev())
            .take_while(|(a, b)| unchanged(a, b))
            .count();
        let mut region = Region::default();
        let (new_middle, old_middle) = (
            &new[prefix..new.len() - suffix],
            &old[prefix..old.len() - suffix],
        );
        if new_middle.len() == old_middle.len() {
            // The same paints in place: only those that differ changed.
            for (a, b) in new_middle.iter().zip(old_middle) {
                if !unchanged(a, b) {
                    region.add(a.reach);
                    region.add(b.reach);
                }
            }
        } else {
            for step in new_middle.iter().chain(old_middle) {
                region.add(step.reach);
            }
        }
        // Opened among the unchanged leading steps, a backdrop reads what it read before.
        let steady =
            |&(_, backdrop): &&Whole| kept_backdrops && backdrop.is_some_and(|i| i < prefix);
        let read: Vec<Box4> = new_whole
            .iter()
            .chain(&old_whole)
            .filter(|group| !steady(group))
            .map(|&(read, _)| read)
            .collect();
        // What reads the pixels around it is redrawn whole, until nothing more is pulled in.
        loop {
            let pulled: Vec<Box4> = read
                .iter()
                .filter(|group| {
                    region
                        .0
                        .iter()
                        .any(|r| overlaps(**group, *r) && !contains(*r, **group))
                })
                .copied()
                .collect();
            if pulled.is_empty() {
                break;
            }
            for group in pulled {
                region.add(group);
            }
        }
        let frame = [0.0, 0.0, f32::from(self.width), f32::from(self.height)];
        let boxes: Vec<Box4> = region
            .0
            .into_iter()
            .map(|b| intersect(b, frame))
            .filter(|b| !is_empty(*b))
            .collect();
        let area: f32 = boxes.iter().map(|b| (b[2] - b[0]) * (b[3] - b[1])).sum();
        if area > PARTIAL_LIMIT * frame[2] * frame[3] {
            return None;
        }
        Some((
            boxes.into_iter().map(|b| b.map(|v| v as u16)).collect(),
            false,
        ))
    }
}
