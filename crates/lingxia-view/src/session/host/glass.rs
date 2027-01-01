//! Device eligibility stays fixed until the next launch. Each frame also fits its glass
//! to the space left beside both outputs, without changing the retained layout.
//! Only presented frames count, never queued or declined work.
use crate::scene::glass::{GlassShape, GlassTier};
use crate::scene::paint::Paint;
use std::time::Duration;

pub(super) fn frame_work(timing: &super::FrameTiming) -> Duration {
    // A JS rebuild can stall independently of material cost. Keep the worker
    // estimate on adapters without separate scene/encode/submit measurements.
    let worker = if timing.rebuild && timing.gpu_us[..3].iter().any(|&us| us != 0) {
        0
    } else {
        timing.worker_us
    };
    Duration::from_micros(
        worker
            .max(timing.main_work_us)
            .max(timing.gpu_us.iter().sum()),
    )
}

/// Frames judged together, and how long one may take: 60 a second is smooth on any display.
const WINDOW: u8 = 90;
const SMOOTH: Duration = Duration::from_millis(20);

/// Whether one surface's glass keeps up, on that surface's own clock.
#[derive(Default)]
pub(super) struct Watch {
    frames: u8,
    missed: u8,
    last: Option<Duration>,
}

impl Watch {
    #[cfg(all(test, feature = "dev"))]
    pub(super) fn watching(&self) -> bool {
        self.last.is_some()
    }

    /// After a window of consecutive glass frames: whether most of them were smooth.
    pub(super) fn record(
        &mut self,
        now: Duration,
        interval: Duration,
        work: Duration,
    ) -> Option<bool> {
        if interval.is_zero() {
            return None;
        }
        if self
            .last
            .replace(now)
            .is_some_and(|last| now.saturating_sub(last) > interval * 8)
        {
            (self.frames, self.missed) = (0, 0);
        }
        self.frames += 1;
        self.missed += u8::from(work > SMOOTH.max(interval));
        if self.frames < WINDOW {
            return None;
        }
        let missed = self.missed;
        (self.frames, self.missed) = (0, 0);
        Some(missed <= WINDOW / 2)
    }
}

/// Longer than the wait for a refresh: the GPU still owed earlier frames when this one asked for a
/// target. The stage timings are the CPU's and never show that.
pub(super) fn gpu_backlog(drawn: &serde_json::Value, interval: Duration) -> Duration {
    let wait = drawn
        .get("acquireEncodeSubmitPresentUs")
        .and_then(|stages| stages.get(0)?.as_u64())
        .map_or(Duration::ZERO, Duration::from_micros);
    if wait > interval * 3 / 2 {
        wait
    } else {
        Duration::ZERO
    }
}

#[derive(Default)]
pub(super) struct Lights(Vec<[f32; 4]>);

impl Lights {
    pub(super) fn collect(commands: &[Paint]) -> Result<Self, String> {
        let mut transform = kurbo::Affine::IDENTITY;
        let mut bounds = Vec::new();
        for paint in commands {
            match paint {
                Paint::Transform(matrix) => transform = *matrix,
                Paint::Backdrop {
                    clip,
                    glass: Some(m),
                    ..
                } if m.mode == GlassTier::Liquid && m.interactive => {
                    bounds.push(crate::scene::paint::transformed_clip(*clip, transform)?.extent());
                }
                _ => {}
            }
        }
        Ok(Self(bounds))
    }

    pub(super) fn local(&self, point: Option<[f32; 2]>) -> Option<[f32; 2]> {
        point.filter(|p| {
            self.0
                .iter()
                .any(|b| crate::scene::glass::near(*b, *p, 1.0))
        })
    }

    pub(super) fn pressed(&self, point: [f32; 2]) -> bool {
        self.0
            .iter()
            .any(|b| crate::scene::glass::pressed(*b, point, 1.0))
    }
}

/// A press on interactive glass: it lights at once, stays lit under the finger and fades after it.
#[derive(Clone, Copy)]
pub(super) struct Press {
    /// Where the finger went down, in logical pixels.
    pub at: [f32; 2],
    pub started: Duration,
    /// When it lifted, or set off to drag.
    pub released: Option<Duration>,
}

/// A press's light at one moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Glow {
    /// Logical pixels.
    pub radius: f32,
    pub intensity: f32,
    /// The next frame differs.
    pub moving: bool,
}

impl Press {
    const PULSE: Duration = Duration::from_millis(420);
    const FADE: Duration = Duration::from_millis(250);
    const HELD: f32 = 0.3;

    pub(super) fn glow(&self, now: Duration) -> Option<Glow> {
        let t =
            (now.saturating_sub(self.started).as_secs_f32() / Self::PULSE.as_secs_f32()).min(1.0);
        let rise = (t / 0.14).min(1.0);
        let pulse = rise * (1.0 - t).powf(1.8) * 0.90;
        let held = self.released.map_or(1.0, |at| {
            let gone = now.saturating_sub(at).as_secs_f32() / Self::FADE.as_secs_f32();
            (1.0 - gone).max(0.0).powf(1.8)
        });
        if t >= 1.0 && held <= 0.0 {
            return None;
        }
        Some(Glow {
            radius: 28.0 + 115.0 * t.sqrt(),
            intensity: pulse.max(Self::HELD * rise * held),
            moving: t < 1.0 || self.released.is_some(),
        })
    }

    /// Ends the hold; whether that changed anything.
    pub(super) fn release(&mut self, now: Duration) -> bool {
        let held = self.released.is_none();
        self.released.get_or_insert(now);
        held
    }

    /// Ends the hold once the finger is dragging rather than pressing.
    pub(super) fn drag(&mut self, to: [f32; 2], now: Duration) -> bool {
        let [dx, dy] = [to[0] - self.at[0], to[1] - self.at[1]];
        dx * dx + dy * dy > 10.0 * 10.0 && self.release(now)
    }
}

/// The bar's selected cell, followed from frame to frame: flat at rest, a lens while it slides.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Cell {
    /// The bar and the cell in it, as last drawn.
    at: Option<([f32; 4], [f32; 4])>,
    moved: Option<Duration>,
    /// How much of a lens the last frame drew, and when.
    lens: f32,
    drawn: Duration,
}

impl Cell {
    const SWELL: Duration = Duration::from_millis(90);
    const SETTLE: Duration = Duration::from_millis(220);
    const FRAME: Duration = Duration::from_millis(16);

    /// Takes the cell's place in this frame and answers how much of a lens it is, `0..=1`.
    pub(super) fn follow(&mut self, at: Option<([f32; 4], [f32; 4])>, now: Duration) -> f32 {
        match (self.at, at) {
            (Some((bar, was)), Some((same, is))) if bar == same => {
                if was != is {
                    self.moved = Some(now);
                }
            }
            _ => self.moved = None,
        }
        self.at = at;
        let since = now.saturating_sub(std::mem::replace(&mut self.drawn, now));
        let left = self.moved.map_or(0.0, |moved| {
            1.0 - now.saturating_sub(moved).as_secs_f32() / Self::SETTLE.as_secs_f32()
        });
        if left <= 0.0 {
            self.moved = None;
        }
        // At rest no frame was drawn for as long as it rested.
        let since = if self.lens > 0.0 {
            since
        } else {
            since.min(Self::FRAME)
        };
        let swollen = self.lens + since.as_secs_f32() / Self::SWELL.as_secs_f32();
        self.lens = left.clamp(0.0, 1.0).min(swollen);
        self.lens
    }

    /// The last frame drew a lens, which only a later one takes away.
    pub(super) fn is_lens(&self) -> bool {
        self.lens > 0.0
    }
}

/// Apply the app's look to this frame's commands, leaving the retained recipes intact.
/// `opaque`: the solid fill lets nothing through, for an accessibility setting or on the CPU.
pub(super) fn apply(commands: &mut [Paint], cap: GlassTier, opaque: bool) -> Applied {
    let mut result = Applied::default();
    let mut transform = kurbo::Affine::IDENTITY;
    let mut depth = 0;
    for paint in commands {
        match paint {
            Paint::Transform(matrix) => transform = *matrix,
            Paint::Backdrop { .. } => depth += 1,
            Paint::Opacity { alpha, .. } => {
                // A non-root group can need a merged snapshot at capture.
                result.snapshot |= *alpha == 1.0;
                depth += 1;
            }
            Paint::Mask { .. } | Paint::Blur { .. } => depth += 1,
            Paint::PopOpacity | Paint::PopBackdrop | Paint::PopMask(_) | Paint::PopBlur => {
                depth -= 1
            }
            _ => {}
        }
        if let Paint::Backdrop {
            glass: Some(material),
            ..
        } = paint
        {
            // A turned or stretched box has no page to sample behind it.
            let turned = !crate::scene::paint::takes_backdrop(transform, true);
            result.turned |= turned;
            let cap = if turned { GlassTier::Solid } else { cap };
            result.eligible |= material.mode != GlassTier::Solid && !turned;
            if cap == GlassTier::Solid && material.mode != GlassTier::Solid && !opaque {
                material.fallback_fill = material.plain_fill();
            }
            material.mode = material.mode.min(cap);
            result.tier = result.tier.max(Some(material.mode));
            if material.mode == GlassTier::Liquid {
                result.dynamic |= material.interactive;
                result.parents = result.parents.max(depth - 1);
            }
        }
    }
    result
}

#[derive(Default)]
pub(super) struct Applied {
    /// The most any of them draws; `None` without glass.
    pub tier: Option<GlassTier>,
    pub eligible: bool,
    pub dynamic: bool,
    /// Some lies under a rotation or an uneven scale, which only a plain fill can.
    pub turned: bool,
    parents: u64,
    snapshot: bool,
}

/// Fit the page and chrome together. A glass paint that just lost its capture needs
/// another 1 MiB free to return, so a few pixels of resize cannot toggle it repeatedly.
pub(super) fn fit(
    display: &mut crate::DisplayList,
    previous: &[usize],
    page: &mut Applied,
    host: &mut Applied,
    band: bool,
) -> Result<Vec<usize>, String> {
    use crate::scene::composite::{Layer, Step, plan_budget};
    let liquid = GlassTier::Liquid;
    if page.tier != Some(liquid) && host.tier != Some(liquid) && !band {
        return Ok(Vec::new());
    }
    let limit = plan_budget(display.width, display.height);
    let recovery_limit = if previous.is_empty() {
        limit
    } else {
        limit.saturating_sub(1024 * 1024)
    };
    // Siblings release scratch before the next capture. Beyond the root and
    // open groups, three frames cover glass with mips or a colour filter.
    // Up to 4096 the padded filter also always fits at the coarsest scale.
    let depth = page.parents.max(host.parents);
    let frames = 4 + depth + u64::from(page.snapshot || host.snapshot);
    let frame = u64::from(display.width) * u64::from(display.height) * 4;
    if display.width.max(display.height) <= 4096 && depth <= 30 && frame * frames <= recovery_limit
    {
        return Ok(Vec::new());
    }
    let bar = display
        .animated
        .iter()
        .find(|span| band && span.identity == "lingxia:chrome-material")
        .and_then(|span| {
            span.commands
                .clone()
                .find(|&at| matches!(display.commands[at], Paint::Backdrop { glass: None, .. }))
        });
    let lost = |plan: &crate::scene::composite::Plan| {
        let mut solid = plan.flattened_layers().solid.clone();
        if let Some(at) = bar
            && !plan.steps().iter().any(
                |step| matches!(step, Step::Push(Layer::Backdrop { paint, .. }) if *paint == at),
            )
        {
            solid.push(at);
        }
        solid
    };
    let (plan, _) = display.composition_plan()?.within(limit);
    let mut solid = lost(&plan);
    if !previous.is_empty() {
        let (recover, _) = plan.within(recovery_limit);
        for at in lost(&recover) {
            if previous.contains(&at) && !solid.contains(&at) {
                solid.push(at);
            }
        }
    }
    if solid.is_empty() {
        return Ok(solid);
    }
    for &at in &solid {
        if Some(at) == bar {
            if let Paint::Rect { color, .. } = &mut display.commands[at + 1] {
                color[3] = 255;
            }
            host.tier = Some(GlassTier::Solid);
        } else if let Paint::Backdrop {
            glass: Some(material),
            ..
        } = &mut display.commands[at]
        {
            material.mode = GlassTier::Solid;
            material.fallback_fill[3] = 1.0;
        }
    }
    for (at, [fill, border]) in display.solid_washes(&solid).into_iter().rev() {
        display.commands[at] = border;
        display.insert_before_paint(at, vec![fill]);
    }
    for drawn in [&mut *page, &mut *host] {
        drawn.dynamic = false;
        if drawn.tier.is_some() {
            drawn.tier = Some(GlassTier::Solid);
        }
    }
    for paint in &display.commands {
        if let Paint::Backdrop {
            glass: Some(material),
            ..
        } = paint
            && material.mode == liquid
        {
            let drawn = if material.chrome {
                &mut *host
            } else {
                &mut *page
            };
            drawn.tier = Some(liquid);
            drawn.dynamic |= material.interactive;
        }
    }
    Ok(solid)
}

/// Draws solid glass as plain fills, for pages drawn on the CPU: a page with no other backdrop
/// then needs no composition. A GPU composes cheaper than it draws the page again: on a
/// Snapdragon 865, plain fills kept it busy 60% of a scroll and composed glass 30%.
pub(crate) fn flatten(display: &mut crate::DisplayList) {
    flatten_page(display, false);
}

/// The same for the glass of a page the GPU draws that lies under a rotation or an uneven scale.
pub(super) fn flatten_turned(display: &mut crate::DisplayList) {
    flatten_page(display, true);
}

fn flatten_page(display: &mut crate::DisplayList, turned: bool) {
    let mut replacements = plain(&display.commands, display.scale, turned);
    if !display.washes.is_empty() {
        let solid: Vec<_> = replacements.iter().map(|(at, _)| *at).collect();
        replacements.extend(
            display
                .solid_washes(&solid)
                .into_iter()
                .map(|(at, pair)| (at, Vec::from(pair))),
        );
        replacements.sort_unstable_by_key(|(at, _)| *at);
    }
    for (at, mut paints) in replacements.into_iter().rev() {
        let Some(last) = paints.pop() else { continue };
        let at = at + paints.len();
        display.insert_before_paint(at - paints.len(), paints);
        display.commands[at] = last;
    }
}

/// What to draw in place of each paint that opens or closes solid glass.
fn plain(commands: &[Paint], scale: f32, turned: bool) -> Vec<(usize, Vec<Paint>)> {
    let mut plain = Vec::new();
    // For each open backdrop: whether it is replaced, and then whether it opened an opacity group.
    let mut open: Vec<Option<bool>> = Vec::new();
    let mut transform = kurbo::Affine::IDENTITY;
    for (at, paint) in commands.iter().enumerate() {
        match paint {
            Paint::Transform(matrix) => transform = *matrix,
            Paint::Backdrop {
                node,
                clip,
                opacity,
                glass: Some(material),
                glass_shapes,
                ..
            } if material.mode == GlassTier::Solid
                && !(turned && crate::scene::paint::takes_backdrop(transform, true)) =>
            {
                let grouped = *opacity < 1.0;
                open.push(Some(grouped));
                let mut paints = Vec::new();
                if grouped {
                    paints.push(Paint::Opacity {
                        node: *node,
                        alpha: *opacity,
                    });
                }
                let own = [GlassShape::from_clip(*clip)];
                let shapes = match glass_shapes.as_deref() {
                    Some((shapes, _)) if !shapes.is_empty() => shapes.as_slice(),
                    _ => &own,
                };
                material.plain_paints(shapes, scale, &mut paints);
                if paints.is_empty() {
                    paints.push(Paint::Transform(transform));
                }
                plain.push((at, paints));
            }
            Paint::Backdrop { .. } => open.push(None),
            Paint::PopBackdrop => {
                if let Some(Some(grouped)) = open.pop() {
                    // Commands are counted by position: a paint that changes nothing holds it.
                    let close = if grouped {
                        Paint::PopOpacity
                    } else {
                        Paint::Transform(transform)
                    };
                    plain.push((at, vec![close]));
                }
            }
            _ => {}
        }
    }
    plain
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(style: &str) -> crate::DisplayList {
        let module = crate::session::tests::source(&format!(
            "function render(){{return h('view',{{style:{{width:120,height:120,backgroundColor:'#2244aa',padding:20}}}},h('button',{{onClick(){{}},style:{{width:80,height:56,borderRadius:16,color:'#ffffff',glass:'regular',{style}}}}},h('text',{{}},'Go')))}}",
        ));
        let mut page = crate::ViewSession::new(&module).unwrap();
        page.layout(120, 120, 2.0).unwrap()
    }

    #[test]
    fn phone_glass_needs_no_plan_before_the_draw() {
        use crate::scene::composite::PLANS;
        let mut list = page("");
        (list.width, list.height) = (1290, 2796);
        list.commands.insert(
            0,
            Paint::Opacity {
                node: 0,
                alpha: 0.5,
            },
        );
        list.commands.push(Paint::PopOpacity);
        let mut page = apply(&mut list.commands, GlassTier::Liquid, false);
        assert_eq!(page.tier, Some(GlassTier::Liquid));
        let plans = || PLANS.with(std::cell::Cell::get);
        let before = plans();
        assert!(
            fit(&mut list, &[], &mut page, &mut Applied::default(), false)
                .unwrap()
                .is_empty()
        );
        assert_eq!(plans(), before);
        list.composition_plan().unwrap();
        assert_eq!(plans(), before + 1);
    }

    #[test]
    fn nested_glass_gets_its_own_solid_fill_and_hairline_when_its_parent_gives_way() {
        let module = crate::session::tests::source(
            "function render(){return h('view',{style:{width:'100%',height:'100%',glass:'regular'}},h('view',{style:{width:60,height:40,glass:'clear'}}))}",
        );
        let mut session = crate::ViewSession::new(&module).unwrap();
        session.set_shows_glass(true);
        let mut list = session.layout(7680, 4320, 2.0).unwrap();
        let [(at, _, inner)] = list.washes[..] else {
            panic!("one nested wash")
        };
        let (fill, line) = list.retained.glasses[inner].unwrap().on_glass(false);
        assert!(matches!(list.commands[at], Paint::Rect { color, .. } if color[3] < 255));
        let mut page = apply(&mut list.commands, GlassTier::Liquid, false);
        let lost = fit(&mut list, &[], &mut page, &mut Applied::default(), false).unwrap();
        assert_eq!(lost.len(), 1);
        assert!(matches!(list.commands[at], Paint::Rect { color, .. } if color == fill));
        assert!(
            matches!(list.commands[at + 1], Paint::Border { color, widths, .. }
            if Some(color) == line && widths == [0.5; 4])
        );
    }

    #[test]
    fn a_selected_cell_is_a_lens_only_while_it_slides() {
        let ms = Duration::from_millis;
        let bar = [100., 720., 200., 64.];
        let at = |x: f32| Some((bar, [x, 4., 64., 56.]));
        let mut cell = Cell::default();
        assert_eq!(cell.follow(at(4.), ms(0)), 0.0, "it appears at rest");
        assert_eq!(cell.follow(at(4.), ms(16)), 0.0);
        let first = cell.follow(at(20.), ms(32));
        assert!((0.1..0.3).contains(&first), "it swells: {first}");
        let next = cell.follow(at(68.), ms(48));
        assert!((0.3..0.5).contains(&next), "{next}");
        assert!(cell.is_lens());
        let settling = cell.follow(at(68.), ms(158));
        assert!((settling - 0.5).abs() < 0.01, "{settling}");
        assert_eq!(cell.follow(at(68.), ms(268)), 0.0);
        assert_eq!(cell.follow(at(68.), ms(284)), 0.0);
        let moved_bar = Some(([90., 720., 200., 64.], [4., 4., 64., 56.]));
        assert_eq!(
            cell.follow(moved_bar, ms(300)),
            0.0,
            "another bar is no slide"
        );
    }

    /// On the CPU, whose glass is always solid, the page before and after are the same picture.
    #[test]
    fn solid_glass_is_drawn_without_a_backdrop_and_looks_the_same() {
        for style in ["", "opacity:0.5"] {
            let mut glass = page(style);
            apply(&mut glass.commands, GlassTier::Solid, false);
            let mut flat = page(style);
            apply(&mut flat.commands, GlassTier::Solid, false);
            assert!(flat.requires_composition());
            flatten(&mut flat);
            assert!(!flat.requires_composition(), "{style}");
            assert_eq!(
                flat.commands.len(),
                glass.commands.len() + if style.is_empty() { 2 } else { 3 }
            );
            let (before, after) = (
                glass.rasterize_composited().unwrap().pixels,
                flat.rasterize().unwrap().pixels,
            );
            // The hairline sits inside the shape, not astride its edge: only edge pixels differ.
            let differ = before
                .data_as_u8_slice()
                .as_chunks::<4>()
                .0
                .iter()
                .zip(after.data_as_u8_slice().as_chunks::<4>().0.iter())
                .filter(|(a, b)| a.iter().zip(*b).any(|(a, b)| a.abs_diff(*b) > 6))
                .count();
            assert!(
                differ < 4 * 2 * (160 + 112),
                "{style}: {differ} pixels differ"
            );
        }
    }

    #[test]
    fn glass_in_a_turned_box_is_a_plain_fill_and_the_page_draws() {
        // A pressed Liuli Switch is a lens nobody asked for; it must not fail the page.
        for style in [
            "h('view',{style:{rotate:10}},h('button',{onClick(){},style:{width:60,height:40,glass:'regular'}},'Go'))",
            "h('view',{style:{rotate:10}},h('switch',{value:true,'aria-label':'s',onChange(){},style:{width:60,height:30,thumbPart:{width:20,height:20,glass:'clear'}}}))",
        ] {
            let module = crate::session::tests::source(&format!(
                "function render(){{return h('view',{{style:{{width:120,height:120,padding:20}}}},{style},h('view',{{style:{{width:20,height:20,glass:'regular'}}}}))}}"
            ));
            let mut page = crate::ViewSession::new(&module).unwrap();
            page.set_shows_glass(true);
            let mut list = page.layout(120, 120, 2.0).unwrap();
            assert!(list.composition_plan().is_err(), "{style}");
            assert!(apply(&mut list.commands, GlassTier::Liquid, false).turned);
            flatten_turned(&mut list);
            list.composition_plan().unwrap();
            assert!(
                list.requires_composition(),
                "the box beside it keeps its glass"
            );
        }
    }

    #[test]
    fn flattening_keeps_other_backdrops_and_what_counts_commands() {
        let mut mixed = page("");
        flatten(&mut mixed);
        assert!(mixed.requires_composition(), "liquid glass stays");

        let mut page = page("");
        apply(&mut page.commands, GlassTier::Solid, false);
        let texts = |list: &crate::DisplayList| -> Vec<bool> {
            let text = |range: &std::ops::Range<usize>| {
                list.commands[range.clone()]
                    .iter()
                    .any(|paint| matches!(paint, Paint::Text { .. }))
            };
            list.animated
                .iter()
                .map(|span| text(&span.commands))
                .collect()
        };
        page.push_overlay(
            "over",
            vec![Paint::Rect {
                color: [1, 2, 3, 255],
                bounds: [0.0, 0.0, 1.0, 1.0],
                radius: 0.0,
                corners: None,
            }],
        );
        let before = texts(&page);
        flatten(&mut page);
        assert_eq!(texts(&page), before);
        let over = page.animated.last().unwrap().commands.clone();
        assert!(matches!(
            page.commands[over],
            [Paint::Rect {
                color: [1, 2, 3, 255],
                ..
            }]
        ));
    }

    #[test]
    fn remote_hover_has_no_light_even_outside_a_corner() {
        let lights = Lights(vec![[20.0, 20.0, 40.0, 40.0]]);
        assert_eq!(lights.local(Some([320.0, 40.0])), None);
        assert_eq!(lights.local(Some([260.0, 260.0])), None);
        assert!(lights.local(Some([319.0, 40.0])).is_some());
    }

    #[test]
    fn a_gpu_that_falls_behind_counts_but_a_refresh_wait_does_not() {
        let interval = Duration::from_micros(16_667);
        let backlog = |us: u64| {
            gpu_backlog(
                &serde_json::json!({"acquireEncodeSubmitPresentUs": [us, 300, 200, 100]}),
                interval,
            )
        };
        assert_eq!(backlog(16_000), Duration::ZERO);
        assert_eq!(backlog(45_000), Duration::from_millis(45));
        assert_eq!(
            gpu_backlog(&serde_json::json!({}), interval),
            Duration::ZERO
        );
    }

    const MS: fn(u64) -> Duration = Duration::from_millis;

    #[test]
    fn a_press_lights_until_the_finger_lifts_or_drags() {
        let mut press = Press {
            at: [50.0, 50.0],
            started: MS(1000),
            released: None,
        };
        let glow = |press: &Press, ms| press.glow(MS(ms));
        assert!(glow(&press, 1060).unwrap().moving);
        let held = glow(&press, 9000).unwrap();
        assert!(held.intensity > 0.2 && !held.moving, "{held:?}");
        assert!(
            !press.drag([55.0, 52.0], MS(9000)),
            "a finger is never still"
        );
        assert!(press.drag([50.0, 80.0], MS(9000)));
        assert!(!press.release(MS(9100)), "already released");
        let fading = glow(&press, 9100).unwrap();
        assert!(fading.intensity < held.intensity && fading.moving);
        assert_eq!(glow(&press, 9250), None);
    }

    #[test]
    fn a_press_beside_the_glass_is_not_on_it() {
        let lights = Lights(vec![[100.0, 100.0, 60.0, 44.0]]);
        assert!(lights.pressed([130.0, 120.0]));
        assert!(lights.pressed([95.0, 120.0]), "a finger's reach");
        assert!(!lights.pressed([80.0, 120.0]));
        assert!(
            lights.local(Some([80.0, 120.0])).is_some(),
            "a hover still nears it"
        );
    }

    #[test]
    fn work_leaves_out_js_rebuilds_and_the_vsync_acquire() {
        let mut timing = super::super::FrameTiming {
            rebuild: true,
            worker_us: 90_000,
            gpu_us: [1000, 4000, 2000, 1000],
            ..Default::default()
        };
        assert_eq!(frame_work(&timing), MS(8));
        timing.gpu_us = [0, 0, 0, 1000];
        assert_eq!(frame_work(&timing), MS(90));
        let presenter = [16_000, 800, 600, 600];
        let present = crate::renderer::present_work_us(presenter.iter().sum(), Some(presenter));
        assert_eq!(present, 2000);
    }

    #[test]
    fn only_a_sustained_miss_is_noted() {
        let run = |frames: u64, gap: u64, interval: u64, work: fn(u64) -> u64| {
            let mut watch = Watch::default();
            let mut at = 0;
            (0..frames).any(|i| {
                at += if i % 60 == 0 { gap } else { interval };
                watch.record(MS(at), MS(interval), MS(work(i))) == Some(false)
            })
        };
        assert!(run(90, 16, 16, |_| 30));
        assert!(
            !run(900, 16, 16, |i| if i % 3 == 0 { 60 } else { 6 }),
            "spikes"
        );
        assert!(!run(900, 5000, 16, |_| 60), "short bursts");
        assert!(!run(900, 8, 8, |_| 16), "60 a second on a 120Hz display");
    }
}
