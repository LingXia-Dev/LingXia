use super::*;
use crate::interaction::scroll::FIELD_REVEAL_MARGIN;
use crate::session::state::PatchOp;
use std::collections::HashSet;

/// Where the whole data tree waits for the frame's `__lingxiaCreateView` to take it.
const VIEW_DATA: &str = "__lingxiaViewData";

/// Installed once per JS context so frames call held functions instead of parsing source strings.
const FRAME_HOOKS_SCRIPT: &str = "\
globalThis.__lingxiaFrameInvoke = function(held, now, revision, envJson, winJson) {\
  const data = globalThis.__lingxiaViewData;\
  globalThis.__lingxiaViewData = undefined;\
  if (held > 0) __lingxiaWireAck(held);\
  __lingxiaSetNow(now);\
  return __lingxiaPrepare(__lingxiaRender, __lingxiaCreateView(data, JSON.parse(envJson), revision), JSON.parse(winJson), true);\
};\
globalThis.__lingxiaClearViewData = function() {\
  globalThis.__lingxiaViewData = undefined;\
};\
globalThis.__lingxiaWindowsInvoke = function(held, winJson) {\
  if (held > 0) __lingxiaWireAck(held);\
  return __lingxiaPrepareWindows(JSON.parse(winJson));\
};\
globalThis.__lingxiaDispatchHeld = function(handle, value, time, detail) {\
  return __lingxiaDispatch(handle, value === null ? undefined : JSON.parse(value),\
    time === null ? undefined : time, detail === null ? undefined : JSON.parse(detail));\
};";

enum FrameInvoke {
    None,
    Windows(String),
    Full {
        now: u64,
        revision: u64,
        env_json: String,
        win_json: String,
    },
}

pub(super) fn frame_hook(
    context: &crate::engine::JSContext,
    name: &str,
) -> Result<crate::engine::JSFunc, rong::RongJSError> {
    if let Ok(func) = context.global().get::<_, crate::engine::JSFunc>(name) {
        return Ok(func);
    }
    context.eval::<()>(Source::from_bytes(FRAME_HOOKS_SCRIPT))?;
    context.global().get::<_, crate::engine::JSFunc>(name)
}

impl ViewSession {
    /// Brings the isolate's data copy current: replays journal writes when possible, else stages
    /// the whole tree on the `__lingxiaViewData` global for `__lingxiaFrameInvoke` to take.
    fn sync_view_data(&mut self, metrics: &mut crate::FrameMetrics) -> Result<(), String> {
        use crate::engine::{JSArray, JSFunc, JSObject};
        let revision = self.state.revision();
        let replayed = match self.state.journal() {
            Some((from, ops)) => {
                let started = std::time::Instant::now();
                let replayed = self.execute(|| {
                    let ctx = &self.context;
                    let fail = |e| crate::engine::js_error(ctx, e);
                    let Ok(sync) = ctx.global().get::<_, JSFunc>("__lingxiaSyncData") else {
                        return Ok(false);
                    };
                    let list = JSArray::new(ctx).map_err(fail)?;
                    for (index, op) in ops.iter().enumerate() {
                        let (kind, path, value) = match op {
                            PatchOp::Add { path, value } => ("add", path, Some(value)),
                            PatchOp::Replace { path, value } => ("replace", path, Some(value)),
                            PatchOp::Remove { path } => ("remove", path, None),
                        };
                        let object = JSObject::new(ctx);
                        object.set("op", kind).map_err(fail)?;
                        object.set("path", path.as_str()).map_err(fail)?;
                        if let Some(value) = value {
                            let value = crate::session::js_tree::to_js(ctx, value).map_err(fail)?;
                            object.set("value", value).map_err(fail)?;
                        }
                        list.set_value(index as u32, object.into_js_value())
                            .map_err(fail)?;
                    }
                    // Numbers, not BigInts: the isolate compares revisions with `===`.
                    sync.call::<_, bool>(None, (from as f64, revision as f64, list))
                        .map_err(fail)
                })?;
                let us = crate::session::metrics::micros(started);
                metrics.view_eval_us += us;
                metrics.view_us += us;
                replayed
            }
            None => false,
        };
        // A replay the isolate refused (fresh context) falls back to the whole tree; the
        // isolate checks the revision either way. Clear any leftover staged tree on replay so
        // an earlier failed render cannot overwrite the replayed state.
        if replayed {
            self.execute(|| {
                let ctx = &self.context;
                frame_hook(ctx, "__lingxiaClearViewData")
                    .and_then(|func| func.call::<_, ()>(None, ()))
                    .map_err(|e| crate::engine::js_error(ctx, e))
            })?;
        } else {
            let data = self
                .state
                .data()
                .ok_or("VIEW_STATE: waiting for first snapshot")?;
            self.execute(|| {
                let ctx = &self.context;
                let fail = |e| crate::engine::js_error(ctx, e);
                let data = crate::session::js_tree::to_js(ctx, data).map_err(fail)?;
                ctx.global().set(VIEW_DATA, data).map_err(fail)?;
                Ok(())
            })?;
        }
        self.state.mark_synced();
        Ok(())
    }

    pub fn render(&mut self, width: u16, height: u16, scale: f32) -> Result<Frame, String> {
        self.prepare(width, height, scale, DisplayList::rasterize)
    }

    pub fn layout(&mut self, width: u16, height: u16, scale: f32) -> Result<DisplayList, String> {
        self.prepare(width, height, scale, Ok)
    }

    pub(crate) fn prepare<T>(
        &mut self,
        width: u16,
        height: u16,
        scale: f32,
        build: impl FnOnce(DisplayList) -> Result<T, String>,
    ) -> Result<T, String> {
        self.prepare_native(width, height, scale, true, None, build)
    }

    /// Native scroll frames reuse the last committed description and never invoke guest JS.
    pub(crate) fn prepare_native<T>(
        &mut self,
        width: u16,
        height: u16,
        scale: f32,
        rebuild: bool,
        offsets: Option<&HashMap<String, f32>>,
        build: impl FnOnce(DisplayList) -> Result<T, String>,
    ) -> Result<T, String> {
        let frame = self.prepare_native_visuals(
            width,
            height,
            scale,
            rebuild,
            offsets,
            &mut FrameAnimations::Disabled,
            build,
        )?;
        // An unanimated frame replaces whatever animation candidates were waiting.
        self.pending_animation = None;
        self.presenting_animation = None;
        Ok(frame)
    }

    /// Render once and throw the frame away, so a module that cannot render is refused
    /// before it replaces one that can; its animations need no presentation.
    #[cfg(feature = "hot-swap")]
    pub(super) fn prepare_trial(
        &mut self,
        width: u16,
        height: u16,
        scale: f32,
    ) -> Result<(), String> {
        self.prepare_native_visuals(
            width,
            height,
            scale,
            true,
            None,
            &mut FrameAnimations::Trial(None),
            |_| Ok(()),
        )?;
        // The next real frame starts the new module's animations afresh.
        self.pending_animation = None;
        self.presenting_animation = None;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn prepare_native_visuals<T>(
        &mut self,
        width: u16,
        height: u16,
        scale: f32,
        rebuild: bool,
        offsets: Option<&HashMap<String, f32>>,
        animation: &mut FrameAnimations<'_>,
        build: impl FnOnce(DisplayList) -> Result<T, String>,
    ) -> Result<T, String> {
        let started = std::time::Instant::now();
        let mut metrics = crate::FrameMetrics::default();
        let result = self.prepare_measured(
            width,
            height,
            scale,
            rebuild,
            offsets,
            animation,
            build,
            &mut metrics,
        )?;
        metrics.total_us = crate::session::metrics::micros(started);
        metrics.generation = self.generation.get();
        metrics.video_orientation = self.renderer.videos.orientation();
        metrics.video_fullscreen = self.renderer.videos.fullscreen();
        if self.eval_phases {
            metrics.view_phases = self.take_eval_phases()?;
        }
        self.metrics = metrics;
        self.check_budgets();
        Ok(result)
    }

    /// Whether a presented frame's commit still names the current View: the latest commit,
    /// or an earlier one of the same layout (frames prepared ahead repaint it, so its
    /// handles and nodes are unchanged).
    pub(crate) fn presented_commit(&self, generation: lifecycle::CommitTicket) -> bool {
        generation == self.generation
            || (self.layout_commit.get() <= generation.get()
                && generation.get() <= self.generation.get())
    }

    /// The commit input made on `generation` applies to: itself while still current, else,
    /// when it is the frame the user saw last, the current View if `identity` is still in it.
    /// A frame prepared after that one must not cost the input; a control that is gone does.
    pub(crate) fn input_commit(
        &self,
        generation: lifecycle::CommitTicket,
        identity: &str,
        layout: bool,
    ) -> Option<lifecycle::CommitTicket> {
        let current = if layout {
            self.presented_layout_commit(generation)
        } else {
            self.presented_commit(generation)
        };
        if current {
            return Some(generation);
        }
        let present = !identity.is_empty()
            && generation.get() != 0
            && generation == self.seen_commit
            && self
                .retained
                .as_ref()
                .is_some_and(|retained| retained.nodes.iter().any(|n| n.identity == identity));
        present.then_some(self.generation)
    }

    /// Clicks handled since the last call.
    pub fn take_clicks(&mut self) -> Vec<ClickRecord> {
        std::mem::take(&mut self.clicks)
    }

    /// Editor geometry queries need the frame's exact layout, not only its nodes: a commit
    /// is valid while no relayout (focus, decoration, paint delta) followed it.
    pub(crate) fn presented_layout_commit(&self, generation: lifecycle::CommitTicket) -> bool {
        generation == self.generation
            || (self.retained_commit.get() <= generation.get()
                && generation.get() <= self.generation.get())
    }

    /// Frames with the same revision share one retained layout: same nodes in the same
    /// order, differing only in animated, scrolled or decorated geometry.
    pub fn layout_revision(&self) -> u64 {
        self.layout_revision
    }

    pub fn frame_metrics(&self) -> &crate::FrameMetrics {
        &self.metrics
    }

    /// Supply a fresh surface epoch after replacement; `None` parks the page.
    pub fn set_animation_surface(
        &mut self,
        surface: Option<lifecycle::SurfaceTicket>,
        now: Duration,
    ) -> Result<(), String> {
        self.set_animation_target(surface, surface.is_some(), now)
    }

    /// A hidden page renders catch-up frames into its kept surface with time parked:
    /// they sample the parked time and a change made meanwhile lands on its end value.
    pub fn set_animation_target(
        &mut self,
        surface: Option<lifecycle::SurfaceTicket>,
        visible: bool,
        now: Duration,
    ) -> Result<(), String> {
        let visible = visible && surface.is_some();
        let retarget = surface != self.animation_surface;
        if !retarget && self.animations.visible() == visible {
            self.animations.set_visible(visible, now)?;
            return Ok(());
        }
        let mut candidate = self.animations.fork();
        if retarget {
            candidate.set_visible(false, now)?;
        }
        // A visibility flip invalidates every waiting frame, so none may be built on.
        let flipped = candidate.visible() != visible;
        candidate.set_visible(visible, now)?;
        self.animations = candidate;
        if retarget || flipped {
            self.pending_animation = None;
            self.presenting_animation = None;
        }
        self.animation_surface = surface;
        Ok(())
    }

    /// Prepare transformed pixels, hit geometry and animation state together.
    /// Only `animation_presented` starts newly inserted effects.
    #[allow(clippy::too_many_arguments)]
    pub fn prepare_animated<'a, T>(
        &mut self,
        width: u16,
        height: u16,
        scale: f32,
        rebuild: bool,
        offsets: Option<&HashMap<String, f32>>,
        now: Duration,
        definitions: impl IntoIterator<Item = (String, crate::animation::Definition)>,
        visible: impl IntoIterator<Item = &'a str>,
        build: impl FnOnce(DisplayList) -> Result<T, String>,
    ) -> Result<T, String> {
        let surface = self
            .animation_surface
            .ok_or("VIEW_ANIMATION: parked page")?;
        let mut timeline = self.animations.fork();
        let animation = timeline.prepare_visible(now, definitions, visible)?;
        let frame = self.prepare_native_visuals(
            width,
            height,
            scale,
            rebuild,
            offsets,
            &mut FrameAnimations::Explicit(&animation),
            build,
        )?;
        self.animations = timeline;
        self.pending_animation = Some((self.generation, surface, animation));
        self.presenting_animation = None;
        Ok(frame)
    }

    /// Collect authored effects and virtual-row lifetimes from the measured View.
    #[allow(clippy::too_many_arguments)]
    pub fn prepare_view_animated<T>(
        &mut self,
        width: u16,
        height: u16,
        scale: f32,
        rebuild: bool,
        offsets: Option<&HashMap<String, f32>>,
        now: Duration,
        build: impl FnOnce(DisplayList) -> Result<T, String>,
    ) -> Result<T, String> {
        self.prepare_view_sampled(
            width, height, scale, rebuild, offsets, now, now, false, build,
        )
    }

    /// The focused editor and its selection.
    pub(super) fn selection(&self) -> Option<(String, [u32; 2])> {
        let id = self.inputs.focused()?;
        Some((id.to_owned(), self.inputs.selection(id)?))
    }

    /// A focused field waits for a frame to be revealed.
    pub fn wants_reveal(&self) -> bool {
        self.reveal_input
    }

    /// The host's scroll input revision for the frames it requests next: a reveal holds its
    /// offsets over older requests made under the same revision.
    pub fn set_offsets_revision(&mut self, revision: u64) {
        self.offsets_revision = Some(revision);
    }

    /// The `<List>` rows the interaction keeps built outside their windows, for the next frames.
    pub fn set_pinned_rows(&mut self, pinned: HashMap<String, Vec<usize>>) {
        self.pinned_rows = pinned;
    }

    /// The regions the reader or a reveal moved that no presented frame shows yet, each with
    /// whether it is at the bottom the host shows: a list there no longer rests where it was laid
    /// out, unless it is back at its end.
    pub fn set_scroll_moves(&mut self, moves: HashMap<String, bool>) {
        self.scroll_moves = moves;
    }

    /// How far measuring had moved each list's rows under the offsets the host sends.
    pub fn set_scroll_bases(&mut self, bases: HashMap<String, (u64, f64)>) {
        self.scroll_bases = bases;
    }

    /// The regions a host glide is moving: a shown glide not among them is over.
    pub fn set_gliding(&mut self, gliding: HashSet<String>) {
        self.gliding = gliding;
    }

    /// Like `prepare_view_animated`, sampling at `sample` (when the frame is expected on
    /// screen). With `ahead`, the frame builds on the newest unpresented frame instead of
    /// replacing it; at most one frame may wait under it.
    #[allow(clippy::too_many_arguments)]
    pub fn prepare_view_sampled<T>(
        &mut self,
        width: u16,
        height: u16,
        scale: f32,
        rebuild: bool,
        offsets: Option<&HashMap<String, f32>>,
        now: Duration,
        sample: Duration,
        ahead: bool,
        build: impl FnOnce(DisplayList) -> Result<T, String>,
    ) -> Result<T, String> {
        let surface = self
            .animation_surface
            .ok_or("VIEW_ANIMATION: parked page")?;
        let base = if ahead {
            if self.presenting_animation.is_some() {
                return Err(super::AHEAD_REFUSED.into());
            }
            // A hidden page's frames park time: nothing carries over, so it starts fresh.
            self.pending_animation
                .as_ref()
                .filter(|(_, s, _)| *s == surface && self.animations.visible())
                .map(|(_, _, frame)| Box::new(frame.clone()))
        } else {
            None
        };
        let time = self.animations.sample_time(now, sample)?;
        self.canvas_frame(time)?;
        let mut timeline = self.animations.fork();
        // A zero scale already reads as reduced motion in the environment.
        let duration_scale = self.environment["motionScale"]
            .as_f64()
            .filter(|scale| *scale > 0.0)
            .unwrap_or(1.0);
        timeline.set_motion(crate::animation::Motion {
            reduced: self.environment["reducedMotion"].as_bool() == Some(true),
            scale: duration_scale.clamp(0.01, 10.0),
        })?;
        let has_base = base.is_some();
        let mut animation = FrameAnimations::Collected {
            inventory: self.animation_inventory.clone(),
            timeline: Box::new(timeline),
            now,
            sample,
            base,
            frame: None,
            visible: Default::default(),
        };
        let result = self.prepare_native_visuals(
            width,
            height,
            scale,
            rebuild,
            offsets,
            &mut animation,
            build,
        )?;
        let FrameAnimations::Collected {
            inventory,
            timeline,
            frame,
            visible,
            ..
        } = animation
        else {
            unreachable!()
        };
        self.animation_inventory = inventory;
        self.animations = *timeline;
        self.animation_visible = visible;
        self.metrics.ghosts = frame.as_ref().map_or(0, |frame| frame.ghosts().len());
        self.metrics.layout_motions = frame.as_ref().map_or(0, |frame| frame.layout_motions());
        let frame = frame.map(|frame| (self.generation, surface, *frame));
        if has_base && frame.is_some() {
            self.presenting_animation = self.pending_animation.take();
        } else {
            self.presenting_animation = None;
        }
        self.pending_animation = frame;
        self.metrics.animation_frames = self.animations.frames_per_second(now);
        self.metrics.frame_callbacks = self.frame_callbacks(now);
        Ok(result)
    }

    pub fn set_animation_covered(&mut self, covered: bool) {
        self.animations.set_covered(covered);
    }

    pub fn view_animation_wakeup(&self, now: Duration) -> Result<crate::animation::Wakeup, String> {
        // A new WebGPU canvas ring shows from the next frame's scene build.
        #[cfg(feature = "gpu")]
        if self.animations.visible() && !self.animations.covered() && self.has_new_ring() {
            return Ok(crate::animation::Wakeup::NextFrame);
        }
        let next = self
            .animations
            .next_wakeup(now, self.animation_visible.iter().map(|id| &**id))?;
        Ok(next.earliest(self.canvas_wakeup(now)?))
    }

    /// Whether motion that ends is still running: endless animations do not count.
    pub fn view_animation_moving(&self, now: Duration) -> Result<bool, String> {
        Ok(self
            .animations
            .finite_wakeup(now, self.animation_visible.iter().map(|id| &**id))?
            == crate::animation::Wakeup::NextFrame)
    }

    /// Acknowledge on the owning View thread after native presentation succeeds.
    /// Stale acknowledgements leave a newer candidate intact.
    pub fn animation_presented(
        &mut self,
        surface: lifecycle::SurfaceTicket,
        generation: lifecycle::CommitTicket,
        now: Duration,
    ) -> Result<bool, String> {
        if generation.get() > self.seen_commit.get() {
            self.seen_commit = generation;
        }
        crate::layout::list_layout::presented(&mut self.lists, generation.get());
        let matches = |candidate: &Option<(
            lifecycle::CommitTicket,
            lifecycle::SurfaceTicket,
            crate::animation::Prepared,
        )>| {
            candidate
                .as_ref()
                .is_some_and(|(g, s, _)| *g == generation && *s == surface)
        };
        if self.animation_surface != Some(surface) {
            return Ok(false);
        }
        // The older frame presents first; the newer one, built on it, stays pending.
        let slot = if matches(&self.presenting_animation) {
            &mut self.presenting_animation
        } else if matches(&self.pending_animation) {
            self.presenting_animation = None;
            &mut self.pending_animation
        } else {
            return Ok(false);
        };
        self.animations
            .validate_presentation(&slot.as_ref().unwrap().2, now)?;
        let (_, _, frame) = slot.take().unwrap();
        self.animations.presented(frame, now)?;
        Ok(true)
    }

    pub fn animation_wakeup<'a>(
        &self,
        now: Duration,
        visible: impl IntoIterator<Item = &'a str>,
    ) -> Result<crate::animation::Wakeup, String> {
        self.animations.next_wakeup(now, visible)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn prepare_measured<T>(
        &mut self,
        width: u16,
        height: u16,
        scale: f32,
        rebuild: bool,
        offsets: Option<&HashMap<String, f32>>,
        animation: &mut FrameAnimations<'_>,
        build: impl FnOnce(DisplayList) -> Result<T, String>,
        metrics: &mut crate::FrameMetrics,
    ) -> Result<T, String> {
        let mut reveal_input = self.reveal_input
            || self
                .viewport
                .is_some_and(|viewport| viewport != (width, height, scale));
        let rebuild = rebuild || self.input_rebuild || self.reveal_input;
        let native_relayout = !rebuild
            && !self.reads_viewport
            && self.lists.is_empty()
            && self.input_records.is_some()
            && self.viewport.is_some_and(|(_, _, old_scale)| {
                old_scale == scale && self.viewport != Some((width, height, scale))
            });
        let mut native_input = native_relayout
            || (!rebuild
                && (self.input_dirty || self.pointer_dirty)
                && self.input_records.is_some()
                && self.viewport == Some((width, height, scale)));
        let offsets_given = offsets.is_some();
        let mut offsets = offsets.unwrap_or(&self.scroll_offsets).clone();
        crate::layout::list_layout::settle_moves(
            &mut self.lists,
            &self.scroll_moves,
            &self.gliding,
        );
        // The host's offsets predate an anchor it has not shown a frame for, or the end a list
        // rests at: there the list is where this session last put it.
        let mut placements = HashMap::<String, crate::scene::node::Placement>::new();
        // The host's offsets may predate measuring in frames it has not shown yet: they move by
        // what that measuring moved.
        for (id, (epoch, basis)) in crate::layout::list_layout::bases(&self.lists) {
            let from = self
                .scroll_bases
                .get(id)
                .filter(|(known, _)| offsets_given && *known == epoch)
                .map(|(_, from)| *from);
            if let Some(at) = offsets.get_mut(id)
                && let Some(from) = from
            {
                *at += (basis - from) as f32;
            }
            let placement = placements.entry(id.clone()).or_default();
            placement.basis = (from.unwrap_or(basis), basis);
            placement.epoch = epoch;
        }
        for (id, glide) in crate::layout::list_layout::unsettled(&self.lists) {
            if let Some(offset) = self.scroll_offsets.get(id) {
                offsets.insert(id.clone(), *offset);
                // A glide's frames carry it; the host steps it from there.
                if !glide {
                    placements.entry(id.clone()).or_default().placed = Some(true);
                }
            }
        }
        for (id, end) in crate::layout::list_layout::resting_at_end(&self.lists) {
            if !self.scroll_moves.contains_key(id)
                && offsets
                    .get(id)
                    .is_some_and(|at| (at - end).abs() > crate::layout::list_layout::AT_END)
            {
                offsets.insert(id.clone(), end);
                placements.entry(id.clone()).or_default().placed = Some(false);
            }
        }
        // A reveal the host has not seen yet holds; scroll input since the reveal wins, and an
        // offset the host already requests needs no holding.
        if self.revealed_revision.is_none() || self.revealed_revision != self.offsets_revision {
            self.revealed_offsets.clear();
        }
        self.revealed_offsets.retain(|id, to| {
            let requested = offsets.get(id).copied().unwrap_or(0.0);
            if (requested - *to).abs() < 0.5 {
                false
            } else {
                offsets.insert(id.clone(), *to);
                true
            }
        });
        if offsets.len() > 4096 || offsets.values().any(|offset| !offset.is_finite()) {
            return Err("VIEW_SCROLL: invalid offsets".into());
        }
        if !self.ready_to_render() {
            return Err("VIEW_STATE: waiting for first snapshot or bridge ready".into());
        }
        if width == 0
            || height == 0
            || width > 4096
            || height > 4096
            || !scale.is_finite()
            || scale <= 0.0
        {
            return Err("VIEW_VIEWPORT: invalid dimensions".into());
        }
        self.canvas_answer()?;
        // A WebGPU canvas shows through a player the scene build adds once its ring exists, and a
        // retained layout would never add it.
        #[cfg(feature = "gpu")]
        if self.take_new_ring() {
            crate::webgpu::ring::trace(format_args!("scene rebuilt for a new canvas ring"));
            self.retained = None;
        }
        // Drawings made outside render repaint the canvases this layout already shows.
        if !rebuild && let Some(records) = self.input_records.clone() {
            let settled = self.viewport == Some((width, height, scale));
            self.take_canvas(&records, settled)?;
        }
        let mut window_only = None;
        // The retained layout is this frame's when it composes without a render.
        if !rebuild
            && !self.input_dirty
            && !self.pointer_dirty
            && self.viewport == Some((width, height, scale))
            && self.retained.is_some()
        {
            self.canvas_settle(false)?;
        }
        if !rebuild
            && !self.input_dirty
            && !self.pointer_dirty
            && self.viewport == Some((width, height, scale))
            && let Some(retained) = &self.retained
        {
            if let Some(records) = &self.input_records {
                animation.validate(records)?;
            }
            let started = std::time::Instant::now();
            let mut display = animation
                .compose(
                    self.input_records.as_deref().unwrap_or_default(),
                    super::frame_animation::Base::Retained(retained),
                    &offsets,
                    &self.renderer.palette,
                )?
                .0
                .into_owned();
            metrics.compose_us += crate::session::metrics::micros(started);
            // Windows and popover sides follow the layout at rest; animations only paint.
            window_only = crate::layout::list_layout::scroll_windows(
                &display,
                &self.lists,
                &self.pinned_rows,
            )?;
            // A scroll that flipped a popover restyles its `side-*:` paint, without the View.
            let flipped = (display.flipped != self.renderer.flipped
                && self
                    .input_records
                    .as_deref()
                    .is_some_and(crate::interaction::input_state::has_side_styles))
                || display.popover_caps != self.renderer.popover_caps;
            if flipped && window_only.is_none() {
                native_input = true;
            }
            if window_only.is_none() && !flipped {
                let applied = applied_offsets(&display);
                let wanted = display
                    .image_sources()
                    .map(std::borrow::Cow::into_owned)
                    .collect();
                self.bind_cached(&wanted, &display);
                display.bind_images(&self.images)?;
                let mut inputs = self.inputs.clone();
                let old_focus = inputs.focused().map(str::to_owned);
                inputs.decorate(&mut display, &mut self.renderer)?;
                let changed_style = old_focus.as_deref() != inputs.focused()
                    && self.input_records.as_ref().is_some_and(|records| {
                        use crate::protocol::state;
                        const MASK: u32 = (1 << state::FOCUS)
                            | (1 << state::FOCUS_VISIBLE)
                            | (1 << state::FOCUS_WITHIN);
                        records.iter().any(|r| r.has_any_state(MASK))
                    });
                if !changed_style {
                    let input_dirty = inputs.needs_layout(&display);
                    let input_hits = crate::interaction::input_hits::InputHitMap::capture(&display);
                    metrics.nodes = display.nodes.len();
                    metrics.paints = display.paint_count();
                    metrics.cost = display.cost();
                    metrics.top_layer_open = display.top_layer_open();
                    metrics.chrome_snapshot = self.chrome.attach(&mut display);
                    let visible = crate::session::visibility::measure(&display);
                    let canvases = super::canvas::shown(
                        self.input_records.as_deref().unwrap_or_default(),
                        &display,
                    );
                    let anchors = crate::layout::scroll_anchor::capture(
                        self.input_records.as_deref().unwrap_or_default(),
                        &display,
                    );
                    mark_placements(&mut display, &self.lists, &placements);
                    let started = std::time::Instant::now();
                    let frame = build(display)?;
                    self.anchors = anchors;
                    self.canvas_frames.shown = canvases;
                    metrics.build_us += crate::session::metrics::micros(started);
                    let time = self.event_time();
                    self.visibility.note(visible, time);
                    self.input_hits = Some(input_hits);
                    self.inputs = inputs;
                    self.input_dirty = input_dirty;
                    self.pointer_dirty = false;
                    self.commit_images(wanted);
                    self.scroll_offsets = applied;
                    self.advance();
                    return Ok(frame);
                }
            }
        }
        let windows = window_only
            .as_ref()
            .cloned()
            .unwrap_or_else(|| crate::layout::list_layout::current(&self.lists));
        let win_json = if native_input {
            String::new()
        } else {
            serde_json::to_string(&windows).map_err(|e| e.to_string())?
        };
        let invoke = if native_input {
            FrameInvoke::None
        } else if window_only.is_some() {
            FrameInvoke::Windows(win_json.clone())
        } else {
            self.render_invoke(width, height, scale, win_json.clone(), metrics)?
        };
        let mut prepared_js = !native_input;
        let mut revealed = HashMap::new();
        let mut anchors = None;
        let mut keyboard_reveal = self.keyboard_reveal.clone();
        let mut active_shown = self.active_shown.clone();
        let mut visible = Vec::new();
        let mut canvases = Vec::new();
        let candidate = (|| {
            let mut records = if native_input {
                self.input_records.as_ref().unwrap().clone()
            } else {
                self.render_records(
                    &invoke,
                    window_only.is_none(),
                    &windows,
                    &mut offsets,
                    metrics,
                )?
            };
            if let FrameAnimations::Trial(Some(id)) = animation
                && self.inputs.keeps_focus(&records, id)
            {
                // Keep the handler's writes for the actual frame, without committing a new tree.
                return Err(FRAME_DECLINED.to_owned());
            }
            let mut orphan_closed = false;
            let mut inputs = self.inputs.clone();
            let mut uncontrolled = self.uncontrolled.clone();
            let mut lists = self.lists.clone();
            let mut tried_caps = Vec::new();
            let mut settled_caps = false;
            for _ in 0..8 {
                // Drawings the render made, or a handler made for a canvas it mounts.
                self.take_canvas(&records, false)?;
                animation.validate(&records)?;
                inputs.reconcile(&records, &mut self.renderer)?;
                uncontrolled.reconcile(&records);
                let render_records = self.drawn_records(&records, &inputs, &mut uncontrolled)?;
                self.renderer.pressed.clone_from(&self.pressed);
                self.renderer.focused.clone_from(&self.focused_control);
                self.renderer.editing = inputs.focused().map(str::to_owned);
                self.renderer.composing = inputs
                    .focused()
                    .and_then(|id| Some((id.to_owned(), inputs.caret(id)?.0.composition?)));
                let started = std::time::Instant::now();
                let reusable = if !self.input_dirty
                    && !self.pointer_dirty
                    && self.viewport == Some((width, height, scale))
                {
                    self.retained
                        .as_ref()
                        .zip(self.paint_records.as_deref())
                        .and_then(|(retained, previous)| retained.rebind(previous, &render_records))
                        .map(|retained| retained.with_editor_parts(&self.renderer.editor_parts))
                } else {
                    None
                };
                let mut display = if let Some(retained) = reusable {
                    let display = retained.compose(&offsets)?;
                    metrics.compose_us += crate::session::metrics::micros(started);
                    display
                } else {
                    let display = self.renderer.layout_scrolled(
                        &render_records,
                        width,
                        height,
                        scale,
                        &offsets,
                    )?;
                    metrics.layout_us += crate::session::metrics::micros(started);
                    metrics.text_us += self.renderer.text_time.as_micros() as u64;
                    metrics.layout_passes += 1;
                    display
                };
                // A popover placed on another side than its styles assumed paints again in this
                // frame; paint-only styles cannot move it, so the second placement agrees.
                if display.flipped != self.renderer.flipped {
                    self.renderer.flipped = display.flipped.clone();
                    if crate::interaction::input_state::has_side_styles(&render_records) {
                        continue;
                    }
                }
                // An overlay whose editor or invoker unmounted goes with it, in this frame, as
                // when that control blurs.
                if !native_input
                    && !orphan_closed
                    && let Some(close) = self.orphaned_overlays(&records, &display)?
                {
                    orphan_closed = true;
                    self.eval(&close)?;
                    let invoke =
                        self.render_invoke(width, height, scale, win_json.clone(), metrics)?;
                    records =
                        self.render_records(&invoke, true, &windows, &mut offsets, metrics)?;
                    prepared_js = true;
                    continue;
                }
                if reveal_input && let Some(identity) = inputs.focused() {
                    let started = std::time::Instant::now();
                    let before = offsets.clone();
                    display = display.reveal(identity, FIELD_REVEAL_MARGIN, &mut offsets)?;
                    let keyboard = self.renderer.safe_area.keyboard > 0.0;
                    let at = |offsets: &HashMap<String, f32>, id: &str| {
                        offsets.get(id).copied().unwrap_or(0.0)
                    };
                    // The same field, its scroll where the last reveal left it: a keyboard that
                    // shrank since leaves too much room, so the field settles back down.
                    if keyboard
                        && let Some(memo) = keyboard_reveal
                            .as_ref()
                            .filter(|memo| memo.identity == identity)
                        && (at(&before, &memo.scroll) - memo.set).abs() < 0.5
                        && (at(&offsets, &memo.scroll) - memo.set).abs() < 0.5
                    {
                        display = display.settle_reveal(
                            identity,
                            FIELD_REVEAL_MARGIN,
                            &mut offsets,
                            &memo.scroll,
                            memo.origin,
                        )?;
                    }
                    let scroll = display
                        .nodes
                        .iter()
                        .find(|node| node.identity == identity)
                        .and_then(|node| node.scroll_parent.clone());
                    for (id, to) in &offsets {
                        if (to - at(&before, id)).abs() > 0.01 {
                            revealed.insert(id.clone(), *to);
                        }
                    }
                    keyboard_reveal = match scroll {
                        Some(scroll) if keyboard && revealed.contains_key(&scroll) => {
                            let to = revealed[&scroll];
                            let origin = keyboard_reveal
                                .as_ref()
                                .filter(|memo| memo.identity == identity && memo.scroll == scroll)
                                .map_or(at(&before, &scroll), |memo| memo.origin);
                            Some(KeyboardReveal {
                                identity: identity.to_owned(),
                                scroll,
                                origin,
                                set: to,
                            })
                        }
                        _ if keyboard => keyboard_reveal
                            .take()
                            .filter(|memo| memo.identity == identity),
                        _ => None,
                    };
                    metrics.compose_us += crate::session::metrics::micros(started);
                } else if reveal_input {
                    // The focus lands in the frame after the keyboard's inset when the platform
                    // raises the keyboard first; that frame reveals the field.
                    keyboard_reveal = None;
                }
                // A popover newly capped to a sliver: the page scrolls its anchor to make room.
                let short: Vec<_> = display
                    .popover_short
                    .iter()
                    .filter(|(id, ..)| !self.renderer.popover_caps.contains_key(id))
                    .cloned()
                    .collect();
                for (id, scroll, rect) in short {
                    let before = offsets.clone();
                    display =
                        display.reveal_rect(&id, rect, scroll.as_deref(), 0.0, &mut offsets)?;
                    for (scroll, to) in &offsets {
                        if (to - before.get(scroll).copied().unwrap_or(0.0)).abs() > 0.01 {
                            revealed.insert(scroll.clone(), *to);
                        }
                    }
                }
                // The field is revealed first; its popover is capped to what is left.
                if display.popover_caps != self.renderer.popover_caps {
                    if settled_caps {
                        display.popover_caps = self.renderer.popover_caps.clone();
                    } else if tried_caps.contains(&display.popover_caps) {
                        // Caps that come round again settle capped, the safe side: inside the
                        // room and scrollable. One more pass at most.
                        settled_caps = true;
                        let mut settled = self.renderer.popover_caps.clone();
                        for (id, cap) in &display.popover_caps {
                            settled
                                .entry(id.clone())
                                .and_modify(|kept| *kept = kept.min(*cap))
                                .or_insert(*cap);
                        }
                        self.warn_unsettled_popover(&display, &settled);
                        if settled != self.renderer.popover_caps {
                            self.renderer.popover_caps = settled;
                            continue;
                        }
                        display.popover_caps = self.renderer.popover_caps.clone();
                    } else {
                        tried_caps.push(std::mem::replace(
                            &mut self.renderer.popover_caps,
                            display.popover_caps.clone(),
                        ));
                        continue;
                    }
                }
                // The option an editor's keys point at scrolls into view, once per move.
                let active = inputs
                    .focused()
                    .and_then(|id| display.nodes.iter().find(|node| &*node.identity == id))
                    .and_then(|node| node.active_descendant.clone());
                if active != active_shown {
                    let target = active.as_deref().and_then(|active| {
                        display
                            .nodes
                            .iter()
                            .find(|node| node.element_id.as_deref() == Some(active))
                            .map(|node| node.identity.to_string())
                    });
                    if let Some(target) = target {
                        let before = offsets.clone();
                        display = display.reveal(&target, 0.0, &mut offsets)?;
                        for (scroll, to) in &offsets {
                            if (to - before.get(scroll).copied().unwrap_or(0.0)).abs() > 0.01 {
                                revealed.insert(scroll.clone(), *to);
                            }
                        }
                    }
                    active_shown = active;
                }
                let old_focus = inputs.focused().map(str::to_owned);
                inputs.decorate(&mut display, &mut self.renderer)?;
                if self.adopt_editor_parts(&display) {
                    continue;
                }
                // `focus()` may take an editor scrolled out of view: this frame reveals it.
                if inputs.take_focus_requested()
                    && old_focus.as_deref() != inputs.focused()
                    && !reveal_input
                {
                    reveal_input = true;
                    continue;
                }
                if old_focus.as_deref() != inputs.focused() && {
                    use crate::protocol::state;
                    const MASK: u32 = (1 << state::FOCUS)
                        | (1 << state::FOCUS_VISIBLE)
                        | (1 << state::FOCUS_WITHIN);
                    records.iter().any(|r| r.has_any_state(MASK))
                } {
                    continue;
                }
                // Layout that moved above what a plain scroll showed keeps that in place; held
                // like a reveal until the host has the offset.
                let anchored = crate::layout::scroll_anchor::apply(
                    &self.anchors,
                    &records,
                    &display,
                    &offsets,
                    |id| revealed.contains_key(id),
                );
                if !anchored.is_empty() {
                    let mut candidate = offsets.clone();
                    candidate.extend(anchored.iter().map(|(id, to)| (id.clone(), *to)));
                    display = display.retained.compose(&candidate)?;
                    offsets = candidate;
                    revealed.extend(anchored);
                }
                // This frame's own reveals move a list off its end too.
                let mut moves = self.scroll_moves.clone();
                for id in revealed.keys() {
                    moves.insert(id.clone(), false);
                }
                if let Some(windows) = crate::layout::list_layout::reconcile(
                    &records,
                    &mut display,
                    &mut lists,
                    &mut offsets,
                    &self.lists,
                    &self.pinned_rows,
                    &moves,
                    &mut placements,
                )? {
                    let win_json = serde_json::to_string(&windows).map_err(|e| e.to_string())?;
                    prepared_js = true;
                    let started = std::time::Instant::now();
                    let (refined, timings) = self.execute_frame(|| {
                        decode_call(
                            &self.context,
                            |held| {
                                frame_hook(&self.context, "__lingxiaWindowsInvoke")?
                                    .call(None, (held as f64, win_json.clone()))
                            },
                            false,
                            Some(&mut self.wire.borrow_mut()),
                        )
                    })?;
                    records = refined;
                    metrics.add_view(timings);
                    metrics.view_us += crate::session::metrics::micros(started);
                    metrics.view_passes += 1;
                } else {
                    let applied = applied_offsets(&display);
                    let retained = Arc::clone(&display.retained);
                    // An animation composes from the retained layout, which has no glides.
                    let glides: Vec<_> = display
                        .nodes
                        .iter()
                        .filter_map(|node| node.scroll.as_ref())
                        .filter_map(|scroll| Some((scroll.id.clone(), scroll.glide.clone()?)))
                        .collect();
                    let started = std::time::Instant::now();
                    // Recomposition needs the row translations too. Only scroll offsets persist in applied.
                    let (composed, redecorate) = animation.compose(
                        &records,
                        super::frame_animation::Base::Composed(std::borrow::Cow::Owned(display)),
                        &offsets,
                        &self.renderer.palette,
                    )?;
                    display = composed.into_owned();
                    if !glides.is_empty() {
                        for node in std::sync::Arc::make_mut(&mut display.nodes) {
                            if let Some(scroll) = node.scroll.as_mut()
                                && let Some((_, glide)) =
                                    glides.iter().find(|(id, _)| *id == scroll.id)
                            {
                                scroll.glide = Some(glide.clone());
                            }
                        }
                    }
                    mark_placements(&mut display, &lists, &placements);
                    metrics.compose_us += crate::session::metrics::micros(started);
                    if redecorate {
                        inputs.decorate(&mut display, &mut self.renderer)?;
                    }
                    // Once per element, as long as the page lives.
                    for (identity, message) in std::mem::take(&mut self.renderer.text_overflows) {
                        if self.text_overflow_warned.insert(identity) {
                            self.budget_warnings.push(message);
                        }
                    }
                    if !self.budget_warned.contains("listUnbounded")
                        && let Some(hint) = crate::layout::list_layout::unbounded_hint(
                            &records,
                            &display.nodes,
                            &lists,
                        )
                    {
                        self.budget_warned.insert("listUnbounded");
                        self.budget_warnings.push(hint);
                    }
                    crate::layout::list_layout::commit(
                        &mut lists,
                        self.generation.get() + 1,
                        &placements,
                    );
                    let wanted = display
                        .image_sources()
                        .map(std::borrow::Cow::into_owned)
                        .collect();
                    self.bind_cached(&wanted, &display);
                    display.bind_images(&self.images)?;
                    let input_dirty = inputs.needs_layout(&display);
                    let input_hits = crate::interaction::input_hits::InputHitMap::capture(&display);
                    metrics.nodes = display.nodes.len();
                    metrics.paints = display.paint_count();
                    metrics.cost = display.cost();
                    metrics.top_layer_open = display.top_layer_open();
                    metrics.chrome_snapshot = self.chrome.attach(&mut display);
                    visible = crate::session::visibility::measure(&display);
                    canvases = super::canvas::shown(&records, &display);
                    anchors = Some(crate::layout::scroll_anchor::capture(&records, &display));
                    let started = std::time::Instant::now();
                    let frame = build(display)?;
                    metrics.build_us += crate::session::metrics::micros(started);
                    return Ok({
                        (
                            frame,
                            retained,
                            applied,
                            lists,
                            wanted,
                            (inputs, uncontrolled),
                            records,
                            render_records,
                            input_dirty,
                            input_hits,
                        )
                    });
                }
            }
            Err(String::from(
                "VIEW_LIST: window measurement did not converge",
            ))
        })();
        let candidate = candidate.and_then(|candidate| {
            if prepared_js {
                let started = std::time::Instant::now();
                self.eval("__lingxiaCommit()")?;
                metrics.view_us += crate::session::metrics::micros(started);
                self.lowered_due.set(true);
            }
            Ok(candidate)
        });
        match candidate {
            Ok((
                frame,
                retained,
                applied,
                lists,
                wanted,
                (inputs, uncontrolled),
                records,
                render_records,
                input_dirty,
                input_hits,
            )) => {
                let same_geometry = self
                    .input_hits
                    .as_ref()
                    .is_some_and(|old| old.same_geometry(&input_hits));
                self.input_hits = Some(input_hits);
                self.paint_records = Some(render_records);
                self.typing
                    .committed(&self.inputs, &inputs, self.generation.get() + 1);
                self.inputs = inputs;
                self.uncontrolled = uncontrolled;
                self.renderer.canvases.keep_shown(&records);
                if prepared_js {
                    self.canvas_committed(&records);
                }
                let same_view = self
                    .input_records
                    .as_deref()
                    .is_some_and(|old| same_structure(old, &records));
                self.input_records = Some(records);
                self.input_dirty = input_dirty;
                self.pointer_dirty = false;
                self.input_rebuild = false;
                self.reveal_input = false;
                self.pending_inputs = None;
                self.commit_images(wanted);
                let retained_changed = !self
                    .retained
                    .as_ref()
                    .is_some_and(|old| Arc::ptr_eq(old, &retained));
                // A paint delta (pressed, hovered) relays the page out but keeps its nodes and
                // handles, so a tap on the previous frame stays valid.
                let relaid = !same_view && retained_changed;
                if relaid {
                    self.layout_revision += 1;
                }
                self.retained = Some(retained);
                self.lists = lists;
                if let Some(anchors) = anchors {
                    self.anchors = anchors;
                }
                // What waited for this layout: chains to flatten, pictures to take.
                self.canvas_settle(true)?;
                let time = self.event_time();
                self.visibility.note(std::mem::take(&mut visible), time);
                self.canvas_frames.shown = std::mem::take(&mut canvases);
                self.viewport = Some((width, height, scale));
                self.scroll_offsets = applied;
                self.keyboard_reveal = keyboard_reveal;
                self.active_shown = active_shown;
                if !revealed.is_empty() && self.offsets_revision.is_some() {
                    self.revealed_offsets.extend(revealed);
                    self.revealed_revision = self.offsets_revision;
                }
                self.advance();
                if relaid {
                    self.layout_commit = self.generation;
                }
                if retained_changed {
                    // A repaint that left every editor where it was (a pressed field's own
                    // fill) keeps the tap's frame good for its caret hit test.
                    if !(same_view && same_geometry) {
                        self.retained_commit = self.generation;
                    }
                    self.note_boxes();
                }
                if prepared_js {
                    self.uncollected.set(self.uncollected.get() + 1);
                }
                Ok(frame)
            }
            Err(error) => {
                if prepared_js {
                    // A frame the target only declined keeps the user's pending state; any
                    // other failure reverts it, and its error tells the author why.
                    let _ = self.eval(if error == FRAME_DECLINED {
                        "__lingxiaDiscard(true)"
                    } else {
                        "__lingxiaDiscard()"
                    });
                }
                // A slow render on a frame that failed is not this frame's news.
                self.take_overrun();
                // A frame the target declined is not the user's mistake: the focus and text
                // they gave stay, and the next frame shows them (and reveals the field).
                if error == FRAME_DECLINED {
                    self.input_dirty = true;
                } else if let Some(mut previous) = self.pending_inputs.take() {
                    self.typing = Default::default();
                    previous.invalidate_after(&self.inputs)?;
                    self.inputs = previous;
                    self.input_dirty = true;
                    self.input_rebuild = false;
                }
                Err(error)
            }
        }
    }

    /// The full render call for a frame of `width` x `height` device pixels.
    /// Adopts the decorated editors' caret and selection boxes; true when a popover anchored to
    /// one of them must be placed again.
    fn adopt_editor_parts(&mut self, display: &crate::DisplayList) -> bool {
        let parts = display.editor_parts();
        if parts == self.renderer.editor_parts {
            return false;
        }
        self.renderer.editor_parts = parts;
        display
            .retained
            .anchors
            .iter()
            .flatten()
            .any(|a| a.part.is_some())
    }

    fn render_invoke(
        &mut self,
        width: u16,
        height: u16,
        scale: f32,
        win_json: String,
        metrics: &mut crate::FrameMetrics,
    ) -> Result<FrameInvoke, String> {
        let width_dp = width as f32 / scale;
        let height_dp = height as f32 / scale;
        self.sync_view_data(metrics)?;
        let mut environment = self.environment.clone();
        // The page reads one factor; the platform's samples stay a layout contract.
        environment["textScale"] = serde_json::json!(self.renderer.text_scale.factor());
        environment["viewport"] = serde_json::json!({"width":width_dp,"height":height_dp});
        // Crossing the size class lays the page out anew, as an appearance change repaints it.
        let compact = match environment
            .get("sizeClass")
            .and_then(|class| class.as_str())
        {
            Some(class) => class == "compact",
            None => width_dp < 600.0,
        };
        if self
            .compact
            .replace(compact)
            .is_some_and(|was| was != compact)
        {
            self.warm.set(true);
        }
        if environment.get("sizeClass").is_none() {
            environment["sizeClass"] = serde_json::json!(if width_dp < 600.0 {
                "compact"
            } else {
                "regular"
            });
        }
        // The clock is set before every render, so each one reads the time it ran at.
        Ok(FrameInvoke::Full {
            now: self.clock_now(),
            revision: self.state.revision(),
            env_json: environment.to_string(),
            win_json,
        })
    }

    /// Ordinary typing needs new callbacks only if the editor changed.
    pub(super) fn resolve_typing_focus(&mut self, id: Option<&str>) -> Result<(), String> {
        let Some((width, height, scale)) = self.viewport else {
            return Ok(());
        };
        let result = self.prepare_measured(
            width,
            height,
            scale,
            true,
            None,
            &mut FrameAnimations::Trial(id),
            |_| Ok(()),
            &mut Default::default(),
        );
        match result {
            Err(error) if error == FRAME_DECLINED => Ok(()),
            result => result,
        }
    }

    /// Runs `invoke` and decodes its records; a full render whose anchors moved encodes once
    /// more, into the windows they land in.
    fn render_records(
        &mut self,
        invoke: &FrameInvoke,
        full: bool,
        windows: &crate::layout::list_layout::Windows,
        offsets: &mut HashMap<String, f32>,
        metrics: &mut crate::FrameMetrics,
    ) -> Result<std::sync::Arc<[crate::protocol::Record]>, String> {
        let started = std::time::Instant::now();
        let (mut records, timings) = self.execute_frame(|| {
            decode_call(
                &self.context,
                |held| match invoke {
                    FrameInvoke::Full {
                        now,
                        revision,
                        env_json,
                        win_json,
                    } => frame_hook(&self.context, "__lingxiaFrameInvoke")?.call(
                        None,
                        (
                            held as f64,
                            *now as f64,
                            *revision as f64,
                            env_json.clone(),
                            win_json.clone(),
                        ),
                    ),
                    FrameInvoke::Windows(win_json) => {
                        frame_hook(&self.context, "__lingxiaWindowsInvoke")?
                            .call(None, (held as f64, win_json.clone()))
                    }
                    FrameInvoke::None => unreachable!("render_records called for native_input"),
                },
                full,
                Some(&mut self.wire.borrow_mut()),
            )
        })?;
        metrics.add_view(timings);
        if full && records.is_empty() {
            let moved: String = self.execute(|| {
                self.context
                    .global()
                    .get::<_, crate::engine::JSFunc>("__lingxiaTakeMovedAnchors")
                    .and_then(|func| func.call(None, ()))
                    .map_err(|e| crate::engine::js_error(&self.context, e))
            })?;
            let moved: HashMap<String, String> =
                serde_json::from_str(&moved).map_err(|e| e.to_string())?;
            let mut windows = windows.clone();
            if let Some(retained) = &self.retained {
                crate::layout::list_layout::anchor_windows(
                    &self.lists,
                    &retained.nodes,
                    &moved,
                    &mut windows,
                    offsets,
                    &self.pinned_rows,
                )?;
            }
            let win_json = serde_json::to_string(&windows).map_err(|e| e.to_string())?;
            let (refined, timings) = self.execute_frame(|| {
                decode_call(
                    &self.context,
                    |held| {
                        frame_hook(&self.context, "__lingxiaWindowsInvoke")?
                            .call(None, (held as f64, win_json.clone()))
                    },
                    false,
                    Some(&mut self.wire.borrow_mut()),
                )
            })?;
            metrics.add_view(timings);
            records = refined;
        }
        metrics.view_us += crate::session::metrics::micros(started);
        metrics.view_passes += 1;
        let reads = self.words.env_reads();
        self.reads_host_context = reads & 1 != 0;
        self.reads_appearance = reads & 2 != 0;
        self.reads_viewport = reads & 16 != 0;
        self.reads_capsule = reads & 64 != 0;
        self.clock_step = match reads & 12 {
            0 => 0,
            4 => 1000,
            _ => 60_000,
        };
        Ok(records)
    }

    /// The call closing every open picker whose editor, and popover whose invoker, is not in
    /// this layout; a popover opened from code has no owner and stays.
    fn orphaned_overlays(
        &self,
        records: &[crate::protocol::Record],
        display: &DisplayList,
    ) -> Result<Option<String>, String> {
        #[derive(serde::Deserialize)]
        struct Owned {
            picker: Option<String>,
            popovers: Vec<String>,
        }
        if !display.retained.top_layer.iter().any(|top| *top) {
            return Ok(None);
        }
        let owned: String = self.execute(|| {
            self.context
                .hook("__lingxiaOwnedOverlays")
                .map_err(|e| crate::engine::js_error(&self.context, e))
        })?;
        let owned: Owned = serde_json::from_str(&owned).map_err(|e| e.to_string())?;
        let picker = owned.picker.is_some_and(|editor| {
            !display
                .retained
                .nodes
                .iter()
                .any(|node| *node.identity == *editor)
        });
        // The invoker that opened a popover carries its anchor name while it is mounted.
        let popovers: Vec<&str> = owned
            .popovers
            .iter()
            .filter(|id| {
                let name = format!("--lx-popover-{id}");
                !records
                    .iter()
                    .any(|record| crate::protocol::anchors(record, &name))
            })
            .map(String::as_str)
            .collect();
        if !picker && popovers.is_empty() {
            return Ok(None);
        }
        let ids = serde_json::to_string(&popovers).map_err(|e| e.to_string())?;
        Ok(Some(format!("__lingxiaCloseOrphans({picker}, {ids})")))
    }
}

/// The same nodes in the same order with the same callbacks: frames of either describe
/// one View, whatever else (paint, text, geometry) differs.
fn same_structure(old: &[crate::protocol::Record], new: &[crate::protocol::Record]) -> bool {
    let handle = |id: usize| {
        crate::protocol::FIELDS
            .get(id)
            .is_some_and(|(_, kind)| kind.ends_with("handle"))
    };
    old.len() == new.len()
        && old.iter().zip(new).all(|(a, b)| {
            a.tag == b.tag
                && a.parent == b.parent
                && a.key == b.key
                && a.fields
                    .iter()
                    .filter(|(id, _)| handle(*id))
                    .eq(b.fields.iter().filter(|(id, _)| handle(*id)))
        })
}

impl ViewSession {
    /// `records` as a frame lays them out: with the editors' own texts and the styles of what is
    /// focused, checked, pressed or hovered.
    pub(super) fn drawn_records(
        &self,
        records: &[crate::protocol::Record],
        inputs: &crate::interaction::input_state::Inputs,
        uncontrolled: &mut crate::session::uncontrolled::Uncontrolled,
    ) -> Result<Vec<crate::protocol::Record>, String> {
        use crate::interaction::input_state::{apply_checked_styles, apply_side_styles};
        let mut drawn = records.to_vec();
        strip_record_animations(&mut drawn);
        inputs.apply_values(&mut drawn);
        uncontrolled.apply(&mut drawn);
        self.apply_field_texts(records, &mut drawn, inputs.focused(), uncontrolled);
        apply_checked_styles(&mut drawn)?;
        apply_side_styles(&mut drawn, &self.renderer.flipped, self.renderer.rtl)?;
        inputs.apply_styles(&mut drawn)?;
        self.apply_pointer_styles(&mut drawn)?;
        crate::layout::style::cap_popovers(&mut drawn, &self.renderer.popover_caps);
        Ok(drawn)
    }
}

pub(super) fn strip_record_animations(records: &mut [crate::protocol::Record]) {
    let stripped = |id: usize| matches!(id, field::ANIMATION | field::LIST_ITEM_KEYS);
    for record in records {
        // Writing through `fields` copies it; leave records without these fields shared.
        record.fields.retain(|id| !stripped(id));
    }
}

fn applied_offsets(display: &DisplayList) -> HashMap<String, f32> {
    display
        .nodes
        .iter()
        .filter_map(|node| node.scroll.as_ref())
        .map(|scroll| (scroll.id.clone(), scroll.offset))
        .collect()
}

impl ViewSession {
    /// A dev build says once per page that a popover's height kept changing, naming it, so a
    /// real oscillation is found rather than hidden under the settled cap.
    fn warn_unsettled_popover(&mut self, display: &DisplayList, settled: &HashMap<String, f32>) {
        if !self.loud || !self.budget_warned.insert("popoverHeight") {
            return;
        }
        let named: Vec<String> = settled
            .keys()
            .filter_map(|id| display.nodes.iter().find(|node| &*node.identity == id))
            .map(|node| match (&node.element_id, node.test_id.is_empty()) {
                (Some(id), _) => format!("#{id}"),
                (None, false) => format!("[data-testid=\"{}\"]", node.test_id),
                (None, true) => format!("<{}>", node.tag),
            })
            .collect();
        self.budget_warnings.push(format!(
            "VIEW_POPOVER: the height of {} did not settle between capped and uncapped; it stays capped",
            named.join(", ")
        ));
    }
}

/// Tells the host what this frame did to each list's offset; a list it only composed did nothing.
fn mark_placements(
    display: &mut DisplayList,
    lists: &crate::layout::list_layout::Lists,
    placements: &HashMap<String, crate::scene::node::Placement>,
) {
    let placement = |id: &str| {
        let mut placement = placements.get(id).copied().unwrap_or_default();
        placement.basis.1 += f64::from(placement.shift);
        Some(placement)
    };
    // Nodes shared with an earlier frame are copied only if a placement changed.
    let changed = !lists.is_empty()
        && display.nodes.iter().any(|node| {
            node.scroll.as_ref().is_some_and(|scroll| {
                lists.contains_key(&scroll.id) && scroll.placement != placement(&scroll.id)
            })
        });
    if !changed {
        return;
    }
    for node in std::sync::Arc::make_mut(&mut display.nodes) {
        if let Some(scroll) = node.scroll.as_mut()
            && lists.contains_key(&scroll.id)
        {
            scroll.placement = placement(&scroll.id);
        }
    }
}
