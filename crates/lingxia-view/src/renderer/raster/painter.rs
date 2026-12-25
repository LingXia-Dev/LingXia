//! Draws coverage through the clip stack into the frame or the innermost group's surface.
use super::canvas::{self, IRect, Px, Surface};
use super::clip::ClipStack;
use super::coverage::{Coverage, Row};
use super::shader::Shader;

/// What fills the covered pixels.
#[derive(Clone, Copy)]
pub(crate) enum Source<'s> {
    Solid(Px),
    Shade(&'s dyn Shader),
    /// Removes what is drawn: the view beneath the surface shows there.
    Clear,
}

/// What a group does to its content when it closes.
pub(crate) enum Group {
    Opacity(u8),
    /// Multiplied by fades the closing call supplies.
    Mask,
    /// Blurred by this standard deviation in device pixels, then clipped.
    Blur(f32),
}

struct Level {
    surface: Surface,
    group: Group,
    /// A blur's content reaches past the clips it is drawn under: they are kept here and
    /// apply when it closes.
    clips: Option<ClipStack>,
    /// The shared slot a blur fills when it closes.
    slot: Option<usize>,
}

/// Blur groups drawn once a frame and read by every band: a band would otherwise blur the
/// group again over its own rows and their margin.
pub(crate) struct SharedBlurs {
    /// The whole frame the bands make up.
    pub frame: IRect,
    /// Each command's blurred surface, at the index of the command opening it.
    slots: Vec<std::sync::OnceLock<std::sync::Arc<Surface>>>,
}

impl SharedBlurs {
    pub fn new(frame: IRect, commands: usize) -> Self {
        Self {
            frame,
            slots: (0..commands).map(|_| Default::default()).collect(),
        }
    }
}

/// How a blur group opened.
pub(crate) enum BlurOpened {
    /// Its content draws next.
    Drawing,
    /// Another band blurred it: it was drawn from there, and its content is skipped.
    Drawn,
}

/// How far a blur of `sigma` carries content, in device pixels.
pub(super) fn blur_reach(sigma: f32) -> i32 {
    (3.0 * sigma).ceil() as i32 + 1
}

/// Row buffers kept between frames.
#[derive(Default)]
pub(crate) struct Buffers {
    coverage: Vec<u8>,
    clip: Vec<u8>,
    colors: Vec<Px>,
    spans: Vec<(i32, i32)>,
    surfaces: Vec<Vec<Px>>,
    pub(crate) blur: Vec<Px>,
    /// Drawing a hidden page's catch-up frame: it uses resampled copies but makes none,
    /// which would push out the shown page's.
    pub(crate) hidden: bool,
}

pub(crate) struct Painter<'a> {
    frame_px: &'a mut [Px],
    pub frame: IRect,
    pub clips: ClipStack,
    levels: Vec<Level>,
    buffers: &'a mut Buffers,
    /// Some pixel of the frame was cleared: the frame is no longer opaque.
    pub cleared: bool,
    /// Blur groups shared with the other bands of the frame.
    pub shared: Option<std::sync::Arc<SharedBlurs>>,
}

impl<'a> Painter<'a> {
    /// Draws into `frame`, a band of rows or the whole frame, held in `frame_px`.
    pub fn band(frame_px: &'a mut [Px], frame: IRect, buffers: &'a mut Buffers) -> Self {
        Self {
            frame_px,
            frame,
            clips: ClipStack::new(frame),
            levels: Vec::new(),
            buffers,
            cleared: false,
            shared: None,
        }
    }

    /// Opens the blur group of command `index`, whose content draws only inside `within`.
    /// With shared blurs it is blurred once over its whole box: from the shared surface when
    /// another band already did.
    pub fn push_blur(&mut self, sigma: f32, within: Option<IRect>, index: usize) -> BlurOpened {
        let Some(shared) = self.shared.clone() else {
            self.push_within(Group::Blur(sigma), within);
            return BlurOpened::Drawing;
        };
        if let Some(surface) = shared.slots[index].get() {
            let shader = super::shader::SurfaceShader::new(surface, 255);
            self.draw(
                &super::coverage::RectCov::from(surface.rect),
                Source::Shade(&shader),
            );
            return BlurOpened::Drawn;
        }
        let rect = within.unwrap_or(shared.frame).intersect(&shared.frame);
        let clips = Some(std::mem::replace(&mut self.clips, ClipStack::new(rect)));
        let px = self.buffers.surfaces.pop().unwrap_or_default();
        self.levels.push(Level {
            surface: Surface::cleared(px, rect),
            group: Group::Blur(sigma),
            clips,
            slot: Some(index),
        });
        BlurOpened::Drawing
    }

    /// Whether this frame keeps the resampled copies it makes.
    pub fn makes_copies(&self) -> bool {
        !self.buffers.hidden
    }

    /// The box draws land in: the innermost group's surface, or the frame.
    pub fn target_rect(&self) -> IRect {
        self.levels.last().map_or(self.frame, |l| l.surface.rect)
    }

    /// The pixels a draw can change now.
    pub fn visible(&self) -> IRect {
        self.clips.rect.intersect(&self.target_rect())
    }

    pub fn draw(&mut self, shape: &dyn Coverage, source: Source<'_>) {
        let area = shape.bounds().intersect(&self.visible());
        if area.is_empty() {
            return;
        }
        if matches!(source, Source::Clear) {
            self.cleared = true;
        }
        let Self {
            frame_px,
            frame,
            clips,
            levels,
            buffers,
            ..
        } = self;
        let (px, rect): (&mut [Px], IRect) = match levels.last_mut() {
            Some(level) => (level.surface.px.as_mut_slice(), level.surface.rect),
            None => (&mut frame_px[..], *frame),
        };
        let n = area.width();
        if buffers.coverage.len() < n {
            buffers.coverage.resize(n, 0);
            buffers.clip.resize(n, 0);
            buffers.colors.resize(n, [0; 4]);
        }
        let mut spans = std::mem::take(&mut buffers.spans);
        for y in area.y0..area.y1 {
            let source = match source {
                Source::Shade(shader) => match shader.row_color(y) {
                    Some([0, 0, 0, 0]) => continue,
                    Some(color) => Source::Solid(color),
                    None => source,
                },
                _ => source,
            };
            spans.clear();
            shape.spans(y, area.x0, area.x1, &mut spans);
            // Columns the shape or the clips cover fully skip that coverage: only the edges
            // compute it.
            let full = shape.full_span(y);
            let clip_full = clips.full_span(y);
            let pieces = spans.iter().flat_map(|&(x0, x1)| {
                let cut = |span: Option<(i32, i32)>| {
                    span.map_or((x1, x1), |(l, r)| {
                        let l = l.clamp(x0, x1);
                        (l, r.clamp(l, x1))
                    })
                };
                let ((a, b), (c, d)) = (cut(full), cut(clip_full));
                let mut points = [x0, a, b, c, d, x1];
                points.sort_unstable();
                (0..5).map(move |i| (points[i], points[i + 1]))
            });
            let within = |span: Option<(i32, i32)>, x0: i32, x1: i32| {
                span.is_some_and(|(l, r)| l <= x0 && x1 <= r)
            };
            for (x0, x1) in pieces {
                let len = (x1 - x0) as usize;
                if len == 0 {
                    continue;
                }
                let coverage = &mut buffers.coverage[..len];
                let shaped = if within(full, x0, x1) {
                    Row::Full
                } else {
                    shape.row(y, x0, x1, coverage)
                };
                if shaped == Row::Empty {
                    continue;
                }
                let clip = &mut buffers.clip[..len];
                let clipped = if within(clip_full, x0, x1) {
                    Row::Full
                } else {
                    clips.row(y, x0, x1, clip)
                };
                let mask: Option<&[u8]> = match (shaped, clipped) {
                    (_, Row::Empty) => continue,
                    (Row::Full, Row::Full) => None,
                    (Row::Full, _) => Some(clip),
                    (_, Row::Full) => Some(coverage),
                    _ => {
                        for (c, k) in coverage.iter_mut().zip(clip.iter()) {
                            *c = canvas::div255(u32::from(*c) * u32::from(*k)) as u8;
                        }
                        Some(coverage)
                    }
                };
                let dst = canvas::row_mut(px, rect, y, x0, x1);
                match source {
                    Source::Solid(color) => canvas::blend_solid(dst, color, mask),
                    Source::Shade(shader) if mask.is_none() && shader.opaque() => {
                        shader.shade(y, x0, dst)
                    }
                    Source::Shade(shader) => {
                        let colors = &mut buffers.colors[..len];
                        shader.shade(y, x0, colors);
                        canvas::blend_colors(dst, colors, mask);
                    }
                    Source::Clear => canvas::clear(dst, mask),
                }
            }
        }
        buffers.spans = spans;
    }

    /// Opens a group: what is drawn until [`Self::pop`] goes to a surface of its own.
    pub fn push(&mut self, group: Group) {
        self.push_within(group, None);
    }

    /// [`Self::push`] for a group whose content draws only inside `within`: its surface covers
    /// no more, so clearing and compositing it cost no more.
    pub fn push_within(&mut self, group: Group, within: Option<IRect>) {
        let mut clips = None;
        let rect = match group {
            Group::Blur(sigma) => {
                // Content only inside `within`, which holds its spread: past it the surface
                // would blur nothing but clear pixels.
                // Twice its reach past what shows, as the band's margin allows: the box passes
                // read that far, and a blur inside a blur reads past the outer one's surface.
                let rect = self
                    .visible()
                    .inflate(2 * blur_reach(sigma))
                    .intersect(&self.frame);
                let rect = within.map_or(rect, |within| rect.intersect(&within));
                clips = Some(std::mem::replace(&mut self.clips, ClipStack::new(rect)));
                rect
            }
            _ => within.map_or(self.visible(), |within| self.visible().intersect(&within)),
        };
        let px = self.buffers.surfaces.pop().unwrap_or_default();
        self.levels.push(Level {
            surface: Surface::cleared(px, rect),
            group,
            clips,
            slot: None,
        });
    }

    /// Closes the innermost group, drawing it into the one around it. A mask group's content
    /// is first multiplied by `fades`, and kept only inside `keep`.
    pub fn pop(&mut self, fades: &[&dyn MaskFade], keep: Option<&dyn Coverage>) {
        let Some(mut level) = self.levels.pop() else {
            return;
        };
        if let Some(clips) = level.clips.take() {
            self.clips = clips;
        }
        let surface = &mut level.surface;
        match level.group {
            Group::Opacity(alpha) => self.composite(surface, alpha),
            Group::Mask => {
                apply_mask(surface, fades, keep);
                self.composite(surface, 255);
            }
            Group::Blur(sigma) => {
                let rect = surface.rect;
                super::blur::blur(
                    &mut surface.px,
                    rect.width(),
                    rect.height(),
                    sigma,
                    &mut self.buffers.blur,
                );
                // Another band may have filled the slot meanwhile: either surface is the same.
                let kept = level.slot.zip(self.shared.as_ref()).map(|(slot, shared)| {
                    shared.slots[slot]
                        .get_or_init(|| std::sync::Arc::new(std::mem::take(surface)))
                        .clone()
                });
                let surface: &Surface = kept.as_deref().unwrap_or(surface);
                let shader = super::shader::SurfaceShader::new(surface, 255);
                self.draw(
                    &super::coverage::RectCov::from(rect),
                    Source::Shade(&shader),
                );
            }
        }
        let px = std::mem::take(&mut level.surface.px);
        self.buffers.surfaces.push(px);
    }

    /// `surface` at `alpha` over the current target; its content is already clipped.
    fn composite(&mut self, surface: &Surface, alpha: u8) {
        let target = self.target_rect();
        let area = surface.rect.intersect(&target);
        if area.is_empty() {
            return;
        }
        let (px, rect): (&mut [Px], IRect) = match self.levels.last_mut() {
            Some(level) => (level.surface.px.as_mut_slice(), level.surface.rect),
            None => (&mut self.frame_px[..], self.frame),
        };
        for y in area.y0..area.y1 {
            let src = surface.row(y, area.x0, area.x1);
            let dst = canvas::row_mut(px, rect, y, area.x0, area.x1);
            canvas::blend_alpha(dst, src, alpha);
        }
    }

    /// Closes every group still open, as an interrupted display list leaves them.
    pub fn finish(&mut self) {
        while !self.levels.is_empty() {
            self.pop(&[], None);
        }
    }
}

/// A mask layer's alpha at a device pixel.
pub(crate) trait MaskFade {
    fn alpha(&self, x: i32, y: i32) -> u8;
    /// Whether the alpha changes along a row and down a column.
    fn varies(&self) -> [bool; 2] {
        [true, true]
    }
}

impl MaskFade for super::shader::GradientShader {
    fn alpha(&self, x: i32, y: i32) -> u8 {
        self.alpha_at(x, y)
    }

    fn varies(&self) -> [bool; 2] {
        self.varies()
    }
}

pub(super) fn apply_mask(
    surface: &mut Surface,
    fades: &[&dyn MaskFade],
    keep: Option<&dyn Coverage>,
) {
    let rect = surface.rect;
    let mut row = vec![0u8; rect.width()];
    // Each fade's alphas along the row: a fade the same down every column, as one that runs
    // across, is taken once; one the same along a row, as one that runs down, once a row.
    let mut alphas: Vec<(Vec<u8>, [bool; 2])> = fades
        .iter()
        .map(|fade| (Vec::new(), fade.varies()))
        .collect();
    for y in rect.y0..rect.y1 {
        let pixels = surface.row_mut(y, rect.x0, rect.x1);
        if let Some(keep) = keep {
            match keep.row(y, rect.x0, rect.x1, &mut row) {
                Row::Empty => {
                    pixels.fill([0; 4]);
                    continue;
                }
                Row::Full => {}
                Row::Partial => canvas::scale_each(pixels, &row),
            }
        }
        for (fade, (taken, [along, down])) in fades.iter().zip(&mut alphas) {
            if taken.is_empty() || *down {
                taken.clear();
                if *along {
                    taken.extend((rect.x0..rect.x1).map(|x| fade.alpha(x, y)));
                } else {
                    taken.resize(rect.width(), fade.alpha(rect.x0, y));
                }
            }
            canvas::scale_each(pixels, taken);
        }
    }
}

impl From<IRect> for super::coverage::RectCov {
    fn from(r: IRect) -> Self {
        Self::new(r.x0 as f32, r.y0 as f32, r.x1 as f32, r.y1 as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::renderer::raster::clip::ClipShape;
    use crate::renderer::raster::coverage::{RRectCov, RectCov};

    #[test]
    fn a_draw_lands_only_inside_its_clip_and_a_group_fades_as_one() {
        let mut px = vec![[0u8; 4]; 16];
        let mut buffers = Buffers::default();
        let mut painter = Painter::band(&mut px, IRect::frame(4, 4), &mut buffers);
        painter.clips.push(ClipShape::Box(RRectCov::new(
            RectCov::new(1.0, 0.0, 3.0, 4.0),
            [[0.0; 2]; 4],
        )));
        painter.push(Group::Opacity(128));
        let all = RectCov::new(0.0, 0.0, 4.0, 4.0);
        painter.draw(&all, Source::Solid([255, 0, 0, 255]));
        painter.draw(&all, Source::Solid([0, 0, 255, 255]));
        painter.pop(&[], None);
        painter.clips.pop();
        drop(painter);
        assert_eq!(px[0], [0; 4]);
        assert_eq!(px[1], [0, 0, 128, 128]);
        assert_eq!(px[3], [0; 4]);
    }

    #[test]
    fn a_blur_reaches_past_the_clip_it_is_drawn_under_only_when_it_closes() {
        let mut px = vec![[0u8; 4]; 32 * 32];
        let mut buffers = Buffers::default();
        let mut painter = Painter::band(&mut px, IRect::frame(32, 32), &mut buffers);
        painter.push(Group::Blur(2.0));
        painter.draw(
            &RectCov::new(12.0, 12.0, 20.0, 20.0),
            Source::Solid([0, 0, 0, 255]),
        );
        painter.pop(&[], None);
        drop(painter);
        assert!(px[16 * 32 + 9][3] > 0);
        assert!(px[16 * 32 + 16][3] > 200);
        assert_eq!(px[0][3], 0);
    }
}
