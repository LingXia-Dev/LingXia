//! `SurfaceManager` — the stateful per-window driver platforms bind to.
//!
//! Wraps a [`SurfaceGraph`] with the current size band and arbitration policy:
//! open/close requests go through the pure arbiter, width changes resolve the
//! `SizeClass` with hysteresis, and `derive()` produces the `DerivedLayout` the
//! skin renders. All layout decisions stay in the shared core; the platform
//! only maps legacy primitives in and binds the output.

use std::collections::HashMap;

use crate::arbitrate::{OpenOutcome, Policy, arbitrate};
use crate::graph::SurfaceGraph;
use crate::layout::{DEFAULT_HYSTERESIS, DerivedLayout, LayoutPresentationPlan, SizeClass};
use crate::model::{Edge, Surface, SurfaceId};
use crate::{CloseOutcome, ReplaceMainsError, Role, SurfacePresentation, SurfaceSwitcherSnapshot};

/// One window's stateful surface driver.
#[derive(Debug, Clone)]
pub struct SurfaceManager {
    graph: SurfaceGraph,
    presentations: HashMap<SurfaceId, SurfacePresentation>,
    revision: u64,
    policy: Policy,
    width: f64,
    /// Whether `width` is the window's own; an assumed width has no say in hysteresis.
    measured: bool,
    sidebar_width: f64,
    hysteresis: f64,
    size_class: SizeClass,
    /// Most recently explicitly shown aside that could not be admitted as a
    /// dock. It remains live and is projected over the main until hidden.
    overlay_fallback_surface_id: Option<SurfaceId>,
    /// The one aside slot the user maximized over the main, if any. It
    /// restores on a second toggle, a main switch, or the slot collapsing or
    /// losing its last child.
    maximized_slot: Option<crate::SlotKind>,
    /// See [`Self::set_floats_follow_lxapps`].
    floats_follow_lxapps: bool,
    /// The windows of their own that lxapps have open, which are not in the graph: surface id
    /// and app id.
    own_windows: Vec<(SurfaceId, String)>,
    /// The floats, the lowest first: as they were opened, and as the user raised them since.
    float_order: Vec<SurfaceId>,
    /// Sequence of the last plan handed out by [`Self::commit_plan`].
    plan_sequence: u64,
}

impl SurfaceManager {
    /// New manager for a container of `width` logical px, default policy.
    pub fn new(width: f64) -> Self {
        Self::with_policy(width, Policy::default())
    }

    /// New manager laid out for an assumed `width` until the first [`Self::set_width`], which
    /// decides the size class alone.
    pub fn unmeasured(width: f64) -> Self {
        Self {
            measured: false,
            ..Self::new(width)
        }
    }

    pub fn with_policy(width: f64, policy: Policy) -> Self {
        Self {
            graph: SurfaceGraph::new(),
            presentations: HashMap::new(),
            revision: 0,
            policy,
            width,
            measured: true,
            sidebar_width: 0.0,
            hysteresis: DEFAULT_HYSTERESIS,
            size_class: SizeClass::from_width(width),
            overlay_fallback_surface_id: None,
            maximized_slot: None,
            floats_follow_lxapps: false,
            own_windows: Vec::new(),
            float_order: Vec::new(),
            plan_sequence: 0,
        }
    }

    /// On a desktop a float hides and returns with its lxapp. A handheld shows every float of
    /// the plan.
    pub fn set_floats_follow_lxapps(&mut self, follow: bool) {
        self.floats_follow_lxapps = follow;
    }

    /// The window `id`, outside the graph, shows a page of `app_id`, or nothing any more.
    pub fn set_own_window(&mut self, id: &str, app_id: Option<&str>) {
        self.own_windows.retain(|(window, _)| window != id);
        self.own_windows
            .extend(app_id.map(|app| (id.to_string(), app.to_string())));
    }

    /// The lxapps `plan` puts on screen, in the main, an aside or a window of their own; `None`
    /// without a main, where the graph does not know.
    fn lxapps_on_screen(&self, plan: &LayoutPresentationPlan) -> Option<Vec<&str>> {
        let main = plan.active_main_id.as_ref()?;
        let open: Vec<_> = plan
            .aside_slots
            .iter()
            .filter(|slot| slot.visible && !slot.collapsed)
            .collect();
        let main_is_covered = open
            .iter()
            .any(|slot| slot.maximized || self.size_class == SizeClass::Compact);
        let cards = open
            .iter()
            .filter_map(|slot| slot.active_child.as_ref())
            .chain((!main_is_covered).then_some(main))
            .filter_map(|id| self.graph.get(id)?.content.app_id());
        let windows = self.own_windows.iter().map(|(_, app)| app.as_str());
        Some(cards.chain(windows).collect())
    }

    fn place_floats(&self, plan: &mut LayoutPresentationPlan) {
        if !self.floats_follow_lxapps {
            return;
        }
        let Some(mut on_screen) = self.lxapps_on_screen(plan) else {
            return;
        };
        for float in &mut plan.floats {
            let Some(surface) = self.graph.get(&float.id) else {
                continue;
            };
            match surface.owner.app_id() {
                Some(app) => float.visible = on_screen.contains(&app),
                // A page the host opened brings its lxapp on screen for what opens over it.
                None => on_screen.extend(surface.content.app_id()),
            }
        }
    }

    /// Drops the floats that are gone from the order and puts the new ones on top.
    fn follow_floats(&mut self) {
        let floats: Vec<_> = self.graph.floats().iter().map(|it| it.id.clone()).collect();
        self.float_order.retain(|id| floats.contains(id));
        for id in floats {
            if !self.float_order.contains(&id) {
                self.float_order.push(id);
            }
        }
    }

    /// The user pressed float `id`: it lies over the others from now on, also when they come back
    /// with their lxapp. A modal one stays where it is, or it would bury what was opened over it.
    /// Returns whether the order changed.
    pub fn raise_float(&mut self, id: &str) -> bool {
        let plan = self.presentation_plan();
        let shown: Vec<_> = plan.floats.iter().filter(|float| float.visible).collect();
        let Some(at) = shown.iter().position(|float| float.id == id) else {
            return false;
        };
        if shown[at..].iter().any(|float| float.modal) || at + 1 == shown.len() {
            return false;
        }
        self.float_order.retain(|float| float != id);
        self.float_order.push(id.to_string());
        true
    }

    pub fn graph(&self) -> &SurfaceGraph {
        &self.graph
    }
    pub fn size_class(&self) -> SizeClass {
        self.size_class
    }
    pub fn width(&self) -> f64 {
        self.width
    }

    fn workspace_width(&self) -> f64 {
        (self.width - self.sidebar_width).max(0.0)
    }

    fn needs_overlay(&self, id: &str) -> bool {
        self.graph.role_of(id) == Some(crate::model::Role::Aside)
            && (self.size_class == SizeClass::Compact
                || !self
                    .graph
                    .aside_slots_admitted(self.size_class, self.workspace_width(), &self.policy)
                    .into_iter()
                    .find(|slot| slot.children.iter().any(|child| child == id))
                    .is_some_and(|slot| slot.visible))
    }

    fn reconcile_overlay_fallback(&mut self) {
        if self
            .overlay_fallback_surface_id
            .as_deref()
            .is_some_and(|id| !self.needs_overlay(id))
        {
            self.overlay_fallback_surface_id = None;
        }
    }

    /// Update the container width. Returns `true` if the `SizeClass` changed
    /// after hysteresis, i.e. when the skin must re-derive its layout.
    pub fn set_width(&mut self, width: f64) -> bool {
        self.width = width;
        let held = self.measured.then_some(self.size_class);
        self.measured = true;
        let next = SizeClass::resolve(held, width, self.hysteresis);
        let changed = next != self.size_class;
        self.size_class = next;
        self.reconcile_overlay_fallback();
        changed
    }

    /// Report the platform's live sidebar allocation. Mobile/custom hosts use
    /// zero; desktop shells update this during resize and collapse.
    pub fn set_sidebar_width(&mut self, width: f64) -> bool {
        let width = if width.is_finite() {
            width.max(0.0).min(self.width)
        } else {
            0.0
        };
        let changed = (self.sidebar_width - width).abs() > f64::EPSILON;
        self.sidebar_width = width;
        self.reconcile_overlay_fallback();
        changed
    }

    /// Open (or replace by id) a surface through the arbiter at the current size.
    /// Always leaves the graph valid; returns the structured decision.
    pub fn open(&mut self, request: Surface) -> OpenOutcome {
        self.follow_floats();
        let requested_id = request.id.clone();
        let default_presentation = SurfacePresentation::for_content(&request.content);
        let content_changed = self
            .graph
            .get(&requested_id)
            .is_some_and(|surface| surface.content != request.content);
        let (next, mut outcome) = arbitrate(&self.graph, request, &self.policy, self.size_class);
        self.graph = next;
        if outcome.resolved_surface_id == requested_id {
            if content_changed {
                self.presentations
                    .insert(requested_id, default_presentation);
            } else {
                self.presentations
                    .entry(requested_id)
                    .or_insert(default_presentation);
            }
        }
        self.presentations
            .retain(|id, _| self.graph.get(id).is_some());
        self.follow_floats();
        self.bump_revision();
        if outcome.resolved_role == crate::model::Role::Aside {
            let admitted = self
                .graph
                .aside_slots_admitted(self.size_class, self.workspace_width(), &self.policy)
                .into_iter()
                .find(|slot| slot.children.contains(&outcome.resolved_surface_id))
                .is_some_and(|slot| slot.visible);
            outcome.overlay |= self.size_class == SizeClass::Compact || !admitted;
            if outcome.overlay {
                self.overlay_fallback_surface_id = Some(outcome.resolved_surface_id.clone());
            } else {
                self.overlay_fallback_surface_id = None;
            }
        }
        outcome
    }

    pub fn close(&mut self, id: &str) -> CloseOutcome {
        let previous_active_main = self.graph.active_main_id.clone();
        let outcome = self.graph.close(id);
        self.set_own_window(id, None);
        let removed = outcome.removed();
        if self
            .maximized_slot
            .is_some_and(|kind| !self.slot_has_children(kind))
        {
            self.maximized_slot = None;
        }
        // Closing the active main switches to its successor: a main switch
        // restores a maximized aside, the same as selecting one.
        if self.graph.active_main_id != previous_active_main {
            self.restore_maximized_slot();
        }
        if self
            .overlay_fallback_surface_id
            .as_ref()
            .is_some_and(|fallback| removed.contains(fallback))
        {
            let focused = self
                .graph
                .focused_surface_id
                .as_deref()
                .filter(|focused| self.graph.role_of(focused) == Some(crate::model::Role::Aside))
                .map(str::to_string);
            self.overlay_fallback_surface_id =
                focused.filter(|focused| self.needs_overlay(focused));
        }
        for id in removed {
            self.presentations.remove(id);
        }
        if matches!(outcome, CloseOutcome::Closed { .. }) {
            self.bump_revision();
        }
        outcome
    }

    pub fn replace_mains(
        &mut self,
        mains: Vec<(Surface, SurfacePresentation)>,
    ) -> Result<SurfaceSwitcherSnapshot, ReplaceMainsError> {
        let mut ids = std::collections::HashSet::with_capacity(mains.len());
        for (surface, _) in &mains {
            if surface.role != Role::Main {
                return Err(ReplaceMainsError::InvalidRole {
                    surface_id: surface.id.clone(),
                });
            }
            if !ids.insert(surface.id.clone()) {
                return Err(ReplaceMainsError::DuplicateId {
                    surface_id: surface.id.clone(),
                });
            }
        }
        let old_main_ids: Vec<_> = self
            .graph
            .mains()
            .into_iter()
            .map(|surface| surface.id.clone())
            .collect();
        self.remove_presentations(&old_main_ids);

        let (surfaces, presentations): (Vec<_>, Vec<_>) = mains.into_iter().unzip();
        self.graph.replace_mains(surfaces);
        for (surface, presentation) in self.graph.mains().into_iter().zip(presentations) {
            self.presentations.insert(surface.id.clone(), presentation);
        }
        self.presentations
            .retain(|id, _| self.graph.get(id).is_some());
        self.bump_revision();
        Ok(self.switcher_snapshot())
    }

    pub fn open_main(
        &mut self,
        surface: Surface,
        presentation: SurfacePresentation,
    ) -> Result<SurfaceSwitcherSnapshot, ReplaceMainsError> {
        if surface.role != Role::Main {
            return Err(ReplaceMainsError::InvalidRole {
                surface_id: surface.id,
            });
        }
        let surface_id = surface.id.clone();
        // Main registration has a stricter contract than a general open: the
        // requested identity must become that exact main. Bypass aside reuse
        // and role arbitration so a future policy change cannot redirect the
        // request while we publish presentation metadata under the old id.
        self.graph.insert(surface);
        self.presentations.insert(surface_id.clone(), presentation);
        self.presentations
            .retain(|id, _| self.graph.get(id).is_some());
        self.bump_revision();
        self.set_active_main(&surface_id);
        Ok(self.switcher_snapshot())
    }

    /// Add a main without selecting it; the switcher lists it at the end. A main that
    /// already exists keeps its place and takes `presentation`.
    pub fn add_main(
        &mut self,
        surface: Surface,
        presentation: SurfacePresentation,
    ) -> Result<(), ReplaceMainsError> {
        if surface.role != Role::Main {
            return Err(ReplaceMainsError::InvalidRole {
                surface_id: surface.id,
            });
        }
        let surface_id = surface.id.clone();
        self.graph.insert(surface);
        self.presentations.insert(surface_id, presentation);
        self.bump_revision();
        Ok(())
    }

    /// Turn a live aside into the active main in one graph change. The
    /// surface keeps its id and content and joins the end of the switcher;
    /// returns `false` unless `id` is an aside.
    pub fn promote_aside_to_main(&mut self, id: &str, presentation: SurfacePresentation) -> bool {
        let Some(mut surface) = self
            .graph
            .get(id)
            .filter(|surface| surface.role == Role::Aside)
            .cloned()
        else {
            return false;
        };
        if !matches!(self.close(id), CloseOutcome::Closed { .. }) {
            return false;
        }
        surface.role = Role::Main;
        surface.placement = Default::default();
        surface.state = crate::model::SurfaceState::Mounted;
        surface.float = None;
        self.open_main(surface, presentation).is_ok()
    }

    /// Turn a live lxapp main into an aside in one graph change: the surface
    /// keeps its id and content, leaves the switcher (its neighbour becomes
    /// the active main) and joins the side panel at `edge` — unset, the edge
    /// the panel already docks at, else trailing. Returns `false` unless `id`
    /// is an lxapp main other than the stable root; the graph is unchanged
    /// then.
    pub fn demote_main_to_aside(&mut self, id: &str, edge: Option<Edge>) -> bool {
        let Some(mut surface) = self
            .graph
            .get(id)
            .filter(|surface| surface.role == Role::Main)
            .cloned()
        else {
            return false;
        };
        // Only lxapp content: its arbitration is a per-appId singleton, so the
        // re-open below resolves to this very id. A browser main could merge
        // into an existing tab instead, which would lose the surface.
        if self.graph.is_root_main(id)
            || !matches!(
                surface.content,
                crate::SurfaceContent::Lxapp { .. } | crate::SurfaceContent::Page { .. }
            )
        {
            return false;
        }
        let slot_edge = self
            .graph
            .aside_slots(self.size_class)
            .into_iter()
            .find(|slot| slot.kind == surface.content.slot_kind())
            .and_then(|slot| slot.edge);
        let main = surface.clone();
        let presentation = self.presentations.get(id).cloned();
        if !matches!(self.close(id), CloseOutcome::Closed { .. }) {
            return false;
        }
        surface.role = Role::Aside;
        surface.placement = crate::model::Placement {
            edge: Some(edge.or(slot_edge).unwrap_or(Edge::Right)),
            preferred_size: None,
        };
        surface.state = crate::model::SurfaceState::Mounted;
        surface.float = None;
        let outcome = self.open(surface);
        let demoted = outcome.resolved_surface_id == id && outcome.resolved_role == Role::Aside;
        if !demoted {
            // Put the main back rather than leave the app without a node.
            let presentation = presentation
                .clone()
                .unwrap_or_else(|| SurfacePresentation::for_content(&main.content));
            let _ = self.open_main(main, presentation);
            return false;
        }
        if let Some(presentation) = presentation {
            self.presentations.insert(id.to_string(), presentation);
        }
        true
    }

    pub fn close_other_mains(&mut self, keeping: &str) -> Vec<SurfaceId> {
        if self.graph.role_of(keeping) != Some(Role::Main) {
            return Vec::new();
        }
        let targets: Vec<_> = self
            .switcher_snapshot()
            .items
            .into_iter()
            .filter(|item| item.surface_id != keeping && item.closable)
            .map(|item| item.surface_id)
            .collect();
        let removed = targets
            .into_iter()
            .flat_map(|id| self.graph.close(&id).into_removed())
            .collect::<Vec<_>>();
        self.remove_presentations(&removed);
        if !removed.is_empty() {
            self.bump_revision();
        }
        removed
    }

    pub fn close_mains_after(&mut self, id: &str) -> Vec<SurfaceId> {
        let snapshot = self.switcher_snapshot();
        let Some(index) = snapshot.items.iter().position(|item| item.surface_id == id) else {
            return Vec::new();
        };
        let removed = snapshot
            .items
            .into_iter()
            .skip(index + 1)
            .filter(|item| item.closable)
            .flat_map(|item| self.graph.close(&item.surface_id).into_removed())
            .collect::<Vec<_>>();
        self.remove_presentations(&removed);
        if !removed.is_empty() {
            self.bump_revision();
        }
        removed
    }

    fn remove_presentations(&mut self, ids: &[SurfaceId]) {
        for id in ids {
            self.presentations.remove(id);
        }
    }

    pub fn set_presentation(&mut self, id: &str, presentation: SurfacePresentation) -> bool {
        if self.graph.get(id).is_none() {
            return false;
        }
        self.presentations.insert(id.to_string(), presentation);
        self.bump_revision();
        true
    }

    pub fn update_automatic_title(&mut self, id: &str, title: Option<&str>) -> bool {
        let Some(presentation) = self.presentations.get_mut(id) else {
            return false;
        };
        let title = title
            .map(str::trim)
            .filter(|title| !title.is_empty())
            .map(str::to_string);
        if presentation.automatic_title == title {
            return false;
        }
        presentation.automatic_title = title;
        self.bump_revision();
        true
    }

    pub fn rename(&mut self, id: &str, title: Option<&str>) -> bool {
        let Some(presentation) = self.presentations.get_mut(id) else {
            return false;
        };
        if !presentation.capabilities.rename {
            return false;
        }
        presentation.set_custom_title(title);
        self.bump_revision();
        true
    }

    pub fn switcher_snapshot(&self) -> SurfaceSwitcherSnapshot {
        let mut snapshot = SurfaceSwitcherSnapshot::derive(&self.graph, &self.presentations);
        snapshot.revision = self.revision;
        snapshot
    }

    fn bump_revision(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }

    /// Select `id` as the active main. Every call is a user intent to see
    /// main, so a maximized aside slot goes back to its dock first, also when
    /// `id` already is the active main (a click on the selected sidebar row).
    pub fn set_active_main(&mut self, id: &str) -> bool {
        let changed = self.graph.active_main_id.as_deref() != Some(id);
        let active = self.graph.set_active_main(id);
        if active {
            self.overlay_fallback_surface_id = None;
            let restored = self.restore_maximized_slot();
            if changed || restored {
                self.bump_revision();
            }
        }
        active
    }

    /// Take a maximized aside slot back to its dock. The slot keeps its size,
    /// children and collapse state; only the overlay over main goes. Returns
    /// whether a maximized slot was on screen: a maximize the plan was not
    /// presenting (the slot lost admission, or every child is hidden) is
    /// forgotten silently, so the caller's own intent is not swallowed by a
    /// restore nobody can see.
    pub fn restore_maximized_slot(&mut self) -> bool {
        if self.maximized_slot.is_none() {
            return false;
        }
        let presented = self
            .presentation_plan()
            .aside_slots
            .iter()
            .any(|slot| slot.maximized);
        self.maximized_slot = None;
        presented
    }
    pub fn set_focus(&mut self, id: &str) -> bool {
        let focused = self.graph.set_focus(id);
        if focused {
            self.overlay_fallback_surface_id = self.needs_overlay(id).then(|| id.to_string());
        }
        focused
    }

    pub fn show(&mut self, id: &str) -> bool {
        let role = self.graph.role_of(id);
        let activates_main =
            role == Some(Role::Main) && self.graph.active_main_id.as_deref() != Some(id);
        let shown = self.graph.show(id);
        if shown && role == Some(Role::Main) {
            self.overlay_fallback_surface_id = None;
            // Showing a main is an intent to see main: see `set_active_main`.
            let restored = self.restore_maximized_slot();
            if activates_main || restored {
                // `SurfaceGraph::show` performs the selection. Mirror
                // `set_active_main`'s observable switcher revision here.
                self.bump_revision();
            }
        }
        if shown && role == Some(Role::Aside) {
            let admitted = self
                .graph
                .aside_slots_admitted(self.size_class, self.workspace_width(), &self.policy)
                .into_iter()
                .find(|slot| slot.children.iter().any(|child| child == id))
                .is_some_and(|slot| slot.visible);
            if self.size_class == SizeClass::Compact || !admitted {
                self.overlay_fallback_surface_id = Some(id.to_string());
            } else {
                self.overlay_fallback_surface_id = None;
            }
        }
        shown
    }

    /// Bring an aside slot back into view: restore it when collapsed, and
    /// when it has no room to dock beside the main, show its active child as
    /// an overlay (the fallback an explicit open gets). The edge handle of a
    /// collapsed slot and of a slot hidden for lack of room both end here, so
    /// no slot with content is ever out of reach. Returns whether anything
    /// changed.
    pub fn reveal_slot(&mut self, kind: crate::SlotKind) -> bool {
        let restored = self.set_slot_collapsed(kind, false);
        let child = self
            .graph
            .aside_slots(self.size_class)
            .into_iter()
            .find(|slot| slot.kind == kind)
            // Only a mounted child: one hidden by its app stays hidden.
            .and_then(|slot| slot.active_child);
        let Some(child) = child else {
            return restored;
        };
        if self.needs_overlay(&child)
            && self.overlay_fallback_surface_id.as_deref() != Some(child.as_str())
        {
            self.overlay_fallback_surface_id = Some(child);
            self.bump_revision();
            return true;
        }
        restored
    }

    /// Collapse or restore a whole aside slot. Collapsing is the shell's
    /// "put this region away" gesture: nothing closes, so the overlay
    /// fallback for a child of the slot is dropped along with the dock.
    pub fn set_slot_collapsed(&mut self, kind: crate::SlotKind, collapsed: bool) -> bool {
        if !self.graph.set_slot_collapsed(kind, collapsed) {
            return false;
        }
        if collapsed && self.maximized_slot == Some(kind) {
            self.maximized_slot = None;
        }
        if collapsed
            && let Some(id) = self.overlay_fallback_surface_id.clone()
            && self
                .graph
                .get(&id)
                .is_some_and(|surface| surface.content.slot_kind() == kind)
        {
            self.overlay_fallback_surface_id = None;
        }
        true
    }

    /// Whether an aside slot of `kind` holds any content.
    pub fn slot_occupied(&self, kind: crate::SlotKind) -> bool {
        self.slot_has_children(kind)
    }

    pub fn slot_maximized(&self, kind: crate::SlotKind) -> bool {
        self.maximized_slot == Some(kind)
    }

    /// Maximize an aside slot over the main, or restore it. At most one slot
    /// is maximized: maximizing another replaces it. A slot with no children,
    /// one the user collapsed, or one already projected as an overlay (a
    /// compact window, the overlay fallback) cannot be maximized: there is no
    /// dock to leave. Returns whether the state changed.
    pub fn set_slot_maximized(&mut self, kind: crate::SlotKind, maximized: bool) -> bool {
        if !maximized {
            if self.maximized_slot != Some(kind) {
                return false;
            }
            self.maximized_slot = None;
            return true;
        }
        if self.maximized_slot == Some(kind)
            || !self.slot_has_children(kind)
            || self.graph.slot_collapsed(kind)
            || self
                .presentation_plan()
                .aside_slots
                .iter()
                .any(|slot| slot.kind == kind && slot.overlay)
        {
            return false;
        }
        self.maximized_slot = Some(kind);
        true
    }

    fn slot_has_children(&self, kind: crate::SlotKind) -> bool {
        self.graph
            .asides()
            .iter()
            .any(|aside| aside.content.slot_kind() == kind)
    }

    pub fn hide(&mut self, id: &str) -> bool {
        let hidden = self.graph.hide(id);
        if hidden && self.overlay_fallback_surface_id.as_deref() == Some(id) {
            let focused = self
                .graph
                .focused_surface_id
                .as_deref()
                .filter(|focused| self.graph.role_of(focused) == Some(crate::model::Role::Aside))
                .map(str::to_string);
            self.overlay_fallback_surface_id =
                focused.filter(|focused| self.needs_overlay(focused));
        }
        hidden
    }

    /// Derive the platform-agnostic layout output at the current size.
    pub fn derive(&self) -> DerivedLayout {
        let mut derived = self.graph.derive_layout(self.size_class);
        // The graph alone does not know the window; the plan measures the sidebar budget.
        derived.switcher_form = self.presentation_plan().switcher_form;
        derived
    }

    /// The plan to present now, stamped with the next commit sequence. Build
    /// it under the same lock as the state it reflects: a plan built later
    /// carries a higher sequence, so a skin applying plans asynchronously can
    /// drop one that arrives out of order.
    pub fn commit_plan(&mut self) -> LayoutPresentationPlan {
        self.plan_sequence = self.plan_sequence.wrapping_add(1);
        let mut plan = self.presentation_plan();
        plan.sequence = self.plan_sequence;
        plan
    }

    /// Build the stable, skin-bindable [`LayoutPresentationPlan`] at the current
    /// size — the renderable contract platforms reconcile against. Slot
    /// admission respects both the size-class ceiling and the physical fit at
    /// the current width (§3.3).
    pub fn presentation_plan(&self) -> LayoutPresentationPlan {
        let mut plan = self.graph.presentation_plan(
            self.size_class,
            self.width,
            self.workspace_width(),
            &self.policy,
        );
        plan.main_switcher = self.switcher_snapshot();
        if self.size_class == SizeClass::Compact {
            for slot in plan.aside_slots.iter_mut().filter(|slot| slot.visible) {
                slot.overlay = true;
            }
        }
        if let Some(id) = self.overlay_fallback_surface_id.as_deref()
            && let Some(slot) = plan
                .aside_slots
                .iter_mut()
                .find(|slot| slot.children.iter().any(|child| child == id))
            && !slot.collapsed
            && (self.size_class == SizeClass::Compact || !slot.visible)
        {
            slot.visible = true;
            slot.active_child = Some(id.to_string());
            slot.overlay = true;
        }
        if let Some(kind) = self.maximized_slot
            && let Some(slot) = plan
                .aside_slots
                .iter_mut()
                .find(|slot| slot.kind == kind && slot.visible && !slot.collapsed)
            // A slot the plan already shows as an overlay (a compact window,
            // the overlay fallback) has no dock to leave: the maximize is kept
            // for when the dock returns, but the plan does not report it, so
            // skins never reserve docked room for it.
            && !slot.overlay
        {
            slot.maximized = true;
            slot.overlay = true;
        }
        // Keep unified_aside_slot in sync with overlay-fallback & maximize mutations.
        if let Some(unified) = plan.unified_aside_slot.as_mut() {
            unified.visible = plan.aside_slots.iter().any(|slot| slot.visible);
            unified.collapsed =
                !plan.aside_slots.is_empty() && plan.aside_slots.iter().all(|slot| slot.collapsed);
            unified.overlay = self.size_class == SizeClass::Compact
                || plan
                    .aside_slots
                    .iter()
                    .any(|slot| slot.visible && slot.overlay);
            unified.maximized = plan
                .aside_slots
                .iter()
                .any(|slot| slot.visible && slot.maximized);
            if let Some(id) = self.overlay_fallback_surface_id.as_ref()
                && unified.tabs.contains(id)
            {
                unified.active_tab = Some(id.clone());
            }
        }
        self.place_floats(&mut plan);
        plan.floats
            .sort_by_key(|float| self.float_order.iter().position(|id| *id == float.id));
        plan
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Decision;
    use crate::layout::{SplitForm, SwitcherForm};
    use crate::{Edge, Role, Surface, SurfaceContent};

    fn main_s(id: &str) -> Surface {
        Surface::lxapp(id, Role::Main, id)
    }
    fn aside_s(id: &str, edge: Edge) -> Surface {
        let mut s = Surface::lxapp(id, Role::Aside, id);
        s.placement.edge = Some(edge);
        s
    }

    #[test]
    fn reveal_slot_overlays_a_slot_without_room() {
        let mut m = SurfaceManager::new(1200.0);
        m.open(main_s("home"));
        m.open(aside_s("chat", Edge::Right));
        // A Medium window whose sidebar leaves no room to dock beside the
        // main (700 - 184 < 360 + 240): once the open's own fallback is gone
        // (a click on main), the slot is hidden.
        m.set_width(700.0);
        m.set_sidebar_width(184.0);
        assert_eq!(m.size_class(), SizeClass::Regular);
        m.set_active_main("home");
        let hidden = m.presentation_plan();
        let slot = hidden
            .aside_slots
            .iter()
            .find(|s| s.kind == crate::SlotKind::Panel)
            .unwrap();
        assert!(!slot.visible && !slot.collapsed);
        // The edge handle reveals it as an overlay.
        assert!(m.reveal_slot(crate::SlotKind::Panel));
        let shown = m.presentation_plan();
        let slot = shown
            .aside_slots
            .iter()
            .find(|s| s.kind == crate::SlotKind::Panel)
            .unwrap();
        assert!(slot.visible && slot.overlay);
        assert_eq!(slot.active_child.as_deref(), Some("chat"));
        // A collapsed slot is restored the same way.
        m.set_slot_collapsed(crate::SlotKind::Panel, true);
        assert!(m.reveal_slot(crate::SlotKind::Panel));
        assert!(!m.graph().slot_collapsed(crate::SlotKind::Panel));
        // A child its app hid is not brought back by the handle.
        m.hide("chat");
        assert!(!m.reveal_slot(crate::SlotKind::Panel));
        let plan = m.presentation_plan();
        let slot = plan
            .aside_slots
            .iter()
            .find(|s| s.kind == crate::SlotKind::Panel)
            .unwrap();
        assert!(!slot.visible && slot.active_child.is_none());
    }

    #[test]
    fn open_then_derive_on_expanded() {
        let mut m = SurfaceManager::new(1200.0);
        assert_eq!(m.size_class(), SizeClass::Regular);
        assert_eq!(m.open(main_s("home")), Decision::Accepted);
        assert_eq!(
            m.open(aside_s("assistant", Edge::Right)),
            Decision::Accepted
        );
        let d = m.derive();
        assert_eq!(d.split_form, SplitForm::Split);
        assert!(m.graph().is_valid());
    }

    #[test]
    fn aside_on_compact_overlays_without_host_switcher() {
        let mut m = SurfaceManager::new(390.0); // phone width
        assert_eq!(m.size_class(), SizeClass::Compact);
        m.open(main_s("home"));
        // Arbitration preserves the aside role and marks it as a full-screen
        // overlay; compact still has no sidebar switcher.
        assert_eq!(
            m.open(aside_s("assistant", Edge::Right)),
            Decision::FullScreenFallback
        );
        let d = m.derive();
        assert_eq!(d.switcher_form, SwitcherForm::None);
        assert_eq!(d.bottom_owner, crate::BottomOwner::App);
        let slot = &m.presentation_plan().aside_slots[0];
        assert!(slot.visible);
        assert!(slot.overlay);
        assert!(m.graph().is_valid());
    }

    #[test]
    fn collapsing_a_slot_keeps_its_children_alive() {
        let mut m = SurfaceManager::new(1200.0);
        m.open(main_s("home"));
        m.open(aside_s("assistant", Edge::Right));
        m.open(aside_s("notes", Edge::Right));

        assert!(m.set_slot_collapsed(crate::SlotKind::Panel, true));
        let slot = &m.presentation_plan().aside_slots[0];
        assert!(!slot.visible);
        assert!(slot.collapsed);
        assert_eq!(slot.children.len(), 2);

        assert!(m.set_slot_collapsed(crate::SlotKind::Panel, false));
        let slot = &m.presentation_plan().aside_slots[0];
        assert!(slot.visible);
        assert_eq!(slot.children.len(), 2);
    }

    #[test]
    fn a_collapsed_slot_reopens_when_content_arrives_or_is_focused() {
        let mut m = SurfaceManager::new(1200.0);
        m.open(main_s("home"));
        m.open(aside_s("assistant", Edge::Right));

        m.set_slot_collapsed(crate::SlotKind::Panel, true);
        m.open(aside_s("notes", Edge::Right));
        assert!(m.presentation_plan().aside_slots[0].visible);

        m.set_slot_collapsed(crate::SlotKind::Panel, true);
        assert!(m.set_focus("assistant"));
        assert!(m.presentation_plan().aside_slots[0].visible);
    }

    #[test]
    fn a_collapsed_slot_that_loses_its_last_child_starts_open_again() {
        let mut m = SurfaceManager::new(1200.0);
        m.open(main_s("home"));
        m.open(aside_s("assistant", Edge::Right));
        m.set_slot_collapsed(crate::SlotKind::Panel, true);
        m.close("assistant");

        m.open(aside_s("notes", Edge::Right));
        assert!(m.presentation_plan().aside_slots[0].visible);
    }

    #[test]
    fn a_maximized_slot_overlays_the_main_until_restored() {
        let mut m = SurfaceManager::new(1200.0);
        m.open(main_s("home"));
        m.open(aside_s("assistant", Edge::Right));
        assert!(!m.presentation_plan().aside_slots[0].overlay);

        assert!(m.set_slot_maximized(crate::SlotKind::Panel, true));
        assert!(!m.set_slot_maximized(crate::SlotKind::Panel, true));
        let slot = &m.presentation_plan().aside_slots[0];
        assert!(slot.maximized && slot.overlay && slot.visible);
        // Maximize is presentation only: the role and the main are unchanged.
        assert_eq!(m.graph().role_of("assistant"), Some(Role::Aside));
        assert_eq!(m.graph().active_main_id.as_deref(), Some("home"));

        assert!(m.set_slot_maximized(crate::SlotKind::Panel, false));
        let slot = &m.presentation_plan().aside_slots[0];
        assert!(!slot.maximized && !slot.overlay);
    }

    #[test]
    fn maximize_survives_unrelated_commits_and_is_exclusive() {
        let mut m = SurfaceManager::new(1400.0);
        m.open(main_s("home"));
        m.open(aside_s("assistant", Edge::Right));
        let mut terminal = Surface::lxapp("term", Role::Aside, "term");
        terminal.content = SurfaceContent::Native {
            capability: "terminal".to_string(),
            instance_key: None,
        };
        terminal.placement.edge = Some(Edge::Bottom);
        m.open(terminal);

        assert!(m.set_slot_maximized(crate::SlotKind::Native, true));
        // A width change (any re-plan) keeps the user's maximize.
        m.set_width(1300.0);
        let plan = m.presentation_plan();
        let native = plan
            .aside_slots
            .iter()
            .find(|slot| slot.kind == crate::SlotKind::Native)
            .unwrap();
        assert!(native.maximized && native.overlay);

        assert!(m.set_slot_maximized(crate::SlotKind::Panel, true));
        let plan = m.presentation_plan();
        for slot in &plan.aside_slots {
            assert_eq!(slot.maximized, slot.kind == crate::SlotKind::Panel);
        }
    }

    #[test]
    fn a_maximized_slot_shown_as_a_compact_overlay_does_not_report_maximized() {
        let mut m = SurfaceManager::new(1200.0);
        m.open(main_s("home"));
        m.open(aside_s("assistant", Edge::Right));
        assert!(m.set_slot_maximized(crate::SlotKind::Panel, true));

        // Shrinking to compact shows the slot as an overlay anyway: the plan
        // marks it overlay, not maximized, and the user's maximize is kept
        // for when the window is expanded again.
        m.set_width(500.0);
        let slot = &m.presentation_plan().aside_slots[0];
        assert!(slot.overlay && !slot.maximized);
        assert!(m.slot_maximized(crate::SlotKind::Panel));

        m.set_width(1200.0);
        let slot = &m.presentation_plan().aside_slots[0];
        assert!(slot.overlay && slot.maximized);
    }

    #[test]
    fn the_plan_that_presents_a_new_surface_is_never_superseded_by_an_older_commit() {
        let mut m = SurfaceManager::new(1200.0);
        m.open(main_s("home"));
        // A plan committed before the open (one a worker thread may still be
        // delivering) ...
        let before = m.commit_plan();
        m.open(aside_s("browser", Edge::Bottom));
        // ... and the plan committed by the open itself.
        let opened = m.commit_plan();
        assert!(
            opened
                .aside_slots
                .iter()
                .any(|slot| slot.children.contains(&"browser".to_string()))
        );
        assert!(
            !before
                .aside_slots
                .iter()
                .any(|slot| slot.children.contains(&"browser".to_string()))
        );

        // Delivered in order: both apply.
        assert!(before.supersedes(0));
        assert!(opened.supersedes(before.sequence));
        // Delivered out of order: the stale plan is dropped, the one carrying
        // the new surface is kept.
        assert!(!before.supersedes(opened.sequence));
        assert!(opened.supersedes(opened.sequence));
        // The same plan re-delivered, or a query plan, still applies.
        assert!(
            LayoutPresentationPlan {
                sequence: 0,
                ..opened.clone()
            }
            .supersedes(opened.sequence)
        );
    }

    #[test]
    fn committed_plans_carry_an_increasing_sequence() {
        let mut m = SurfaceManager::new(1200.0);
        m.open(main_s("home"));
        let first = m.commit_plan();
        let second = m.commit_plan();
        assert!(first.sequence > 0);
        assert!(second.sequence > first.sequence);
        // A plan built for a query is not a commit.
        assert_eq!(m.presentation_plan().sequence, 0);
        assert_eq!(m.presentation_plan().size_class, second.size_class);
    }

    #[test]
    fn maximize_restores_on_collapse_close_and_main_switch() {
        let mut m = SurfaceManager::new(1200.0);
        m.open(main_s("home"));
        m.open(main_s("other"));
        m.set_active_main("home");
        m.open(aside_s("assistant", Edge::Right));

        m.set_slot_maximized(crate::SlotKind::Panel, true);
        m.set_slot_collapsed(crate::SlotKind::Panel, true);
        assert!(!m.slot_maximized(crate::SlotKind::Panel));
        assert!(!m.set_slot_maximized(crate::SlotKind::Panel, true));
        m.set_slot_collapsed(crate::SlotKind::Panel, false);

        m.set_slot_maximized(crate::SlotKind::Panel, true);
        m.set_active_main("other");
        assert!(!m.slot_maximized(crate::SlotKind::Panel));

        m.set_slot_maximized(crate::SlotKind::Panel, true);
        m.close("assistant");
        assert!(!m.slot_maximized(crate::SlotKind::Panel));
        assert!(!m.set_slot_maximized(crate::SlotKind::Panel, true));
    }

    #[test]
    fn any_intent_to_see_main_restores_a_maximized_aside_first() {
        let mut m = SurfaceManager::new(1200.0);
        m.open(main_s("home"));
        m.open(main_s("other"));
        m.set_active_main("home");
        m.open(aside_s("assistant", Edge::Right));
        let docked = m.presentation_plan().aside_slots[0].clone();

        // Selecting the main that is already selected still restores.
        m.set_slot_maximized(crate::SlotKind::Panel, true);
        let revision = m.switcher_snapshot().revision;
        assert!(m.set_active_main("home"));
        assert!(!m.slot_maximized(crate::SlotKind::Panel));
        assert_ne!(m.switcher_snapshot().revision, revision);
        // The aside keeps its place: same children, still visible and docked.
        let slot = &m.presentation_plan().aside_slots[0];
        assert!(slot.visible && !slot.overlay && !slot.collapsed);
        assert_eq!(slot.children, docked.children);
        assert_eq!(m.graph().role_of("assistant"), Some(Role::Aside));

        // Showing a main (the selected one included).
        m.set_slot_maximized(crate::SlotKind::Panel, true);
        assert!(m.show("home"));
        assert!(!m.slot_maximized(crate::SlotKind::Panel));

        // Admitting a main in the background is not an intent to see it;
        // opening it as the main (open, then select) is.
        m.set_slot_maximized(crate::SlotKind::Panel, true);
        m.open(main_s("third"));
        assert!(m.slot_maximized(crate::SlotKind::Panel));
        assert!(m.set_active_main("third"));
        assert!(!m.slot_maximized(crate::SlotKind::Panel));

        // An aside intent leaves the maximize alone.
        m.set_slot_maximized(crate::SlotKind::Panel, true);
        m.open(aside_s("notes", Edge::Right));
        assert!(m.slot_maximized(crate::SlotKind::Panel));

        // Nothing maximized: re-selecting the active main is not a change.
        m.restore_maximized_slot();
        let revision = m.switcher_snapshot().revision;
        assert!(m.set_active_main("third"));
        assert_eq!(m.switcher_snapshot().revision, revision);
    }

    #[test]
    fn closing_the_active_main_restores_a_maximized_aside() {
        let mut m = SurfaceManager::new(1200.0);
        m.open(main_s("home"));
        m.open(main_s("other"));
        m.set_active_main("other");
        m.open(aside_s("assistant", Edge::Right));
        m.set_slot_maximized(crate::SlotKind::Panel, true);

        // Closing a background main is not a main switch.
        m.open(main_s("third"));
        m.close("third");
        assert!(m.slot_maximized(crate::SlotKind::Panel));

        // Closing the active main is: its successor shows under a docked aside.
        m.close("other");
        assert_eq!(m.graph().active_main_id.as_deref(), Some("home"));
        assert!(!m.slot_maximized(crate::SlotKind::Panel));
        assert!(!m.presentation_plan().aside_slots[0].overlay);
    }

    #[test]
    fn a_maximize_nobody_sees_is_forgotten_without_claiming_a_restore() {
        let mut m = SurfaceManager::new(1200.0);
        m.open(main_s("home"));
        m.open(aside_s("assistant", Edge::Right));
        assert!(m.set_slot_maximized(crate::SlotKind::Panel, true));

        // Every child hidden: the slot is not presented, so there is no
        // overlay on screen for a main intent to take down.
        m.hide("assistant");
        assert!(!m.presentation_plan().aside_slots[0].visible);
        assert!(!m.restore_maximized_slot());
        assert!(!m.slot_maximized(crate::SlotKind::Panel));

        // Shown again, the aside comes back docked.
        m.show("assistant");
        let slot = &m.presentation_plan().aside_slots[0];
        assert!(slot.visible && !slot.maximized && !slot.overlay);

        // A maximize that is on screen reports the restore.
        assert!(m.set_slot_maximized(crate::SlotKind::Panel, true));
        assert!(m.restore_maximized_slot());
    }

    #[test]
    fn an_aside_already_shown_as_an_overlay_cannot_be_maximized() {
        // Compact: every visible aside is already an overlay over the main.
        let mut m = SurfaceManager::new(390.0);
        m.open(main_s("home"));
        m.open(aside_s("assistant", Edge::Right));
        assert!(m.presentation_plan().aside_slots[0].overlay);
        assert!(!m.set_slot_maximized(crate::SlotKind::Panel, true));
        assert!(!m.slot_maximized(crate::SlotKind::Panel));

        // Docked again, it can.
        m.set_width(1200.0);
        assert!(!m.presentation_plan().aside_slots[0].overlay);
        assert!(m.set_slot_maximized(crate::SlotKind::Panel, true));
    }

    #[test]
    fn a_collapsed_compact_slot_does_not_come_back_as_an_overlay() {
        let mut m = SurfaceManager::new(390.0);
        m.open(main_s("home"));
        m.open(aside_s("assistant", Edge::Right));
        assert!(m.presentation_plan().aside_slots[0].overlay);

        m.set_slot_collapsed(crate::SlotKind::Panel, true);
        let slot = &m.presentation_plan().aside_slots[0];
        assert!(!slot.visible);
        assert!(!slot.overlay);
    }

    #[test]
    fn width_changes_recompute_physical_admission_within_a_size_class() {
        let mut manager = SurfaceManager::new(1400.0);
        manager.set_sidebar_width(184.0);
        manager.open(main_s("home"));
        manager.open(aside_s("lxapp", Edge::Right));
        let mut browser = Surface::lxapp("browser", Role::Aside, "browser");
        browser.content = SurfaceContent::Browser {
            initial_url: "https://example.com".to_string(),
            reuse_by_url: true,
        };
        browser.placement.edge = Some(Edge::Right);
        manager.open(browser);
        let mut native = Surface::native("terminal", Role::Aside, "terminal");
        native.placement.edge = Some(Edge::Right);
        manager.open(native);
        // The lxapp and the browser tab share the side panel; the terminal
        // docks as the native slot beside it.
        assert_eq!(
            manager
                .presentation_plan()
                .aside_slots
                .iter()
                .filter(|slot| slot.visible)
                .count(),
            2
        );

        // Both widths are Expanded. After the full sidebar is allocated, only
        // one horizontal slot fits at a 900-wide client area.
        assert!(!manager.set_width(900.0));
        assert_eq!(manager.size_class(), SizeClass::Regular);
        assert_eq!(
            manager
                .presentation_plan()
                .aside_slots
                .iter()
                .filter(|slot| slot.visible)
                .count(),
            1
        );
    }

    #[test]
    fn explicitly_opened_non_fitting_aside_overlays_until_it_can_dock() {
        let mut manager = SurfaceManager::new(500.0);
        manager.open(main_s("home"));
        let outcome = manager.open(aside_s("assistant", Edge::Right));
        assert!(outcome.overlay);
        let slot = &manager.presentation_plan().aside_slots[0];
        assert!(slot.visible);
        assert!(slot.overlay);

        manager.set_width(700.0);
        let slot = &manager.presentation_plan().aside_slots[0];
        assert!(slot.visible);
        assert!(!slot.overlay);
    }

    #[test]
    fn compact_focus_updates_the_overlay_tab() {
        let mut manager = SurfaceManager::new(500.0);
        manager.open(main_s("home"));
        manager.open(aside_s("first", Edge::Right));
        manager.open(aside_s("second", Edge::Right));

        assert!(manager.set_focus("first"));
        let slot = &manager.presentation_plan().aside_slots[0];
        assert_eq!(slot.active_child.as_deref(), Some("first"));
    }

    #[test]
    fn showing_an_existing_main_advances_the_switcher_revision() {
        let mut manager = SurfaceManager::new(1200.0);
        manager.open(main_s("home"));
        manager.open(main_s("workspace"));
        manager.set_active_main("workspace");
        let before = manager.switcher_snapshot();

        assert!(manager.show("home"));
        let after = manager.switcher_snapshot();

        assert_eq!(after.active_surface_id.as_deref(), Some("home"));
        assert!(after.revision > before.revision);
    }

    #[test]
    fn docked_fallback_does_not_reappear_after_later_resize() {
        let policy = Policy {
            main_min_width: 400.0,
            aside_min_width: 240.0,
            ..Policy::default()
        };
        let mut manager = SurfaceManager::with_policy(620.0, policy);
        manager.open(main_s("home"));
        let mut browser = Surface::lxapp("browser", Role::Aside, "browser");
        browser.content = SurfaceContent::Browser {
            initial_url: "https://example.com".to_string(),
            reuse_by_url: true,
        };
        browser.placement.edge = Some(Edge::Right);
        assert!(manager.open(browser).overlay);

        manager.set_width(1000.0);
        manager.open(aside_s("chat", Edge::Right));
        assert!(manager.set_focus("chat"));
        manager.set_width(700.0);

        let visible: Vec<_> = manager
            .presentation_plan()
            .aside_slots
            .into_iter()
            .filter(|slot| slot.visible)
            .map(|slot| slot.kind)
            .collect();
        assert_eq!(visible, vec![crate::SlotKind::Panel]);
    }

    #[test]
    fn live_sidebar_width_controls_physical_admission() {
        let mut manager = SurfaceManager::new(900.0);
        manager.open(main_s("home"));
        manager.open(aside_s("chat", Edge::Right));
        // Two horizontal slots: the side panel and a right-docked terminal.
        let mut native = Surface::native("terminal", Role::Aside, "terminal");
        native.placement.edge = Some(Edge::Right);
        manager.open(native);

        assert_eq!(
            manager
                .presentation_plan()
                .aside_slots
                .iter()
                .filter(|slot| slot.visible)
                .count(),
            2
        );
        manager.set_sidebar_width(300.0);
        assert_eq!(
            manager
                .presentation_plan()
                .aside_slots
                .iter()
                .filter(|slot| slot.visible)
                .count(),
            1
        );
        manager.set_sidebar_width(0.0);
        assert_eq!(
            manager
                .presentation_plan()
                .aside_slots
                .iter()
                .filter(|slot| slot.visible)
                .count(),
            2
        );
    }

    #[test]
    fn width_change_reports_sizeclass_flip_with_hysteresis() {
        let mut m = SurfaceManager::new(1200.0);
        // small nudge that stays expanded → no change reported.
        assert!(!m.set_width(900.0));
        assert_eq!(m.size_class(), SizeClass::Regular);
        // drop to phone width → flips to compact.
        assert!(m.set_width(390.0));
        assert_eq!(m.size_class(), SizeClass::Compact);
        assert!(!m.set_width(599.0));
        assert!(m.set_width(600.0));
        assert_eq!(m.size_class(), SizeClass::Regular);
        // Regular holds just under the boundary.
        assert!(!m.set_width(576.0));
        assert!(m.set_width(575.0));
        assert_eq!(m.size_class(), SizeClass::Compact);
    }

    #[test]
    fn resize_reflows_existing_aside_without_mutating_roles() {
        let mut m = SurfaceManager::new(1200.0);
        m.open(main_s("home"));
        m.open(aside_s("assistant", Edge::Right));
        // expanded: real split, aside stays an aside.
        assert_eq!(m.derive().split_form, SplitForm::Split);
        assert_eq!(m.graph().role_of("assistant"), Some(Role::Aside));
        // shrink to compact: same graph, layout re-flows to full-screen.
        m.set_width(390.0);
        let d = m.derive();
        assert_eq!(d.split_form, SplitForm::FullScreen);
        assert_eq!(d.switcher_form, SwitcherForm::None);
        let slot = &m.presentation_plan().aside_slots[0];
        assert!(slot.visible);
        assert!(slot.overlay);
        // role unchanged → widening back restores the split (reversible).
        assert_eq!(m.graph().role_of("assistant"), Some(Role::Aside));
        m.set_width(1200.0);
        assert_eq!(m.derive().split_form, SplitForm::Split);
    }

    fn workspace() -> SurfacePresentation {
        SurfacePresentation::for_content(&SurfaceContent::Lxapp {
            app_id: "assistant".into(),
            path: None,
        })
    }

    #[test]
    fn promoting_an_aside_appends_it_as_the_active_main() {
        let mut m = SurfaceManager::new(1200.0);
        m.open(main_s("home"));
        m.open(aside_s("assistant", Edge::Right));
        m.open(aside_s("notes", Edge::Right));

        assert!(m.promote_aside_to_main("assistant", workspace()));

        assert_eq!(m.graph().role_of("assistant"), Some(Role::Main));
        assert_eq!(m.graph().active_main_id.as_deref(), Some("assistant"));
        let switcher: Vec<_> = m
            .switcher_snapshot()
            .items
            .into_iter()
            .map(|item| item.surface_id)
            .collect();
        assert_eq!(switcher, ["home", "assistant"]);
        let slot = &m.presentation_plan().aside_slots[0];
        assert_eq!(slot.children, ["notes"]);
        assert!(m.graph().get("assistant").unwrap().placement.edge.is_none());
        assert!(m.graph().is_valid());
    }

    #[test]
    fn promoting_the_last_aside_child_removes_its_slot_and_maximize() {
        let mut m = SurfaceManager::new(1200.0);
        m.open(main_s("home"));
        m.open(aside_s("assistant", Edge::Right));
        assert!(m.set_slot_maximized(crate::SlotKind::Panel, true));

        assert!(m.promote_aside_to_main("assistant", workspace()));

        assert!(m.presentation_plan().aside_slots.is_empty());
        assert!(!m.slot_maximized(crate::SlotKind::Panel));
    }

    #[test]
    fn only_an_aside_can_be_promoted() {
        let mut m = SurfaceManager::new(1200.0);
        m.open(main_s("home"));
        let revision = m.switcher_snapshot().revision;

        assert!(!m.promote_aside_to_main("home", workspace()));
        assert!(!m.promote_aside_to_main("missing", workspace()));

        assert_eq!(m.switcher_snapshot().revision, revision);
        assert_eq!(m.graph().role_of("home"), Some(Role::Main));
    }

    #[test]
    fn demoting_non_root_main_moves_it_to_aside_and_preserves_root() {
        let mut m = SurfaceManager::new(1200.0);
        m.open(main_s("home"));
        m.open(main_s("orders"));
        m.set_active_main("orders");

        // Root cannot be demoted.
        assert!(!m.demote_main_to_aside("home", Some(Edge::Right)));
        assert_eq!(m.graph().role_of("home"), Some(Role::Main));

        // Non-root main moves cleanly into the right aside slot.
        assert!(m.demote_main_to_aside("orders", Some(Edge::Right)));
        assert_eq!(m.graph().role_of("orders"), Some(Role::Aside));
        assert_eq!(m.graph().active_main_id.as_deref(), Some("home"));
        assert!(
            m.presentation_plan()
                .aside_slots
                .iter()
                .any(|slot| slot.children.contains(&"orders".to_string()))
        );
        assert!(m.graph().is_valid());
    }

    #[test]
    fn sidebar_auto_collapses_to_rail_when_free_width_is_below_820() {
        // 784dp unfolded foldable: Regular (< 820 free width) -> 56dp Rail.
        let mut m = SurfaceManager::new(784.0);
        m.open(main_s("home"));
        m.open(main_s("chat"));
        assert_eq!(m.size_class(), SizeClass::Regular);
        assert_eq!(m.presentation_plan().switcher_form, SwitcherForm::Rail);

        // 1024dp Pad without aside: free_width 1024 >= 820 -> expanded Sidebar.
        m.set_width(1024.0);
        assert_eq!(m.presentation_plan().switcher_form, SwitcherForm::Sidebar);

        // Opening a 360dp right aside on 1024dp Pad leaves 664 < 820 -> auto-collapses to Rail.
        m.open(aside_s("orders", Edge::Right));
        assert_eq!(m.presentation_plan().switcher_form, SwitcherForm::Rail);

        // Widening to 1280dp desktop leaves 920 >= 820 -> expands Sidebar again.
        m.set_width(1280.0);
        assert_eq!(m.presentation_plan().switcher_form, SwitcherForm::Sidebar);
    }

    fn float_of(id: &str, owner: crate::SurfaceOwner) -> Surface {
        let mut s = Surface::lxapp(id, Role::Float, "whatever the page is");
        s.owner = owner;
        s
    }
    fn app(id: &str) -> crate::SurfaceOwner {
        crate::SurfaceOwner::Lxapp { app_id: id.into() }
    }
    /// Every float of the plan is listed; these are the ones that show.
    fn showing(m: &SurfaceManager) -> Vec<String> {
        let plan = m.presentation_plan();
        let mounted = |float: &&Surface| float.state == crate::SurfaceState::Mounted;
        let open = m.graph().floats().into_iter().filter(mounted).count();
        assert_eq!(plan.floats.len(), open);
        let shown = plan.floats.into_iter().filter(|float| float.visible);
        shown.map(|float| float.id).collect()
    }
    #[test]
    fn the_first_measurement_decides_the_size_class_alone() {
        for (first, next, class) in [
            (590.0, 595.0, SizeClass::Compact),
            (640.0, 590.0, SizeClass::Regular),
        ] {
            let mut manager = SurfaceManager::unmeasured(700.0);
            assert_eq!(manager.size_class(), SizeClass::Regular);
            manager.set_width(first);
            assert_eq!(manager.size_class(), class);
            assert!(!manager.set_width(next));
        }
    }

    fn desktop(width: f64) -> SurfaceManager {
        let mut m = SurfaceManager::new(width);
        m.set_floats_follow_lxapps(true);
        m.open(main_s("mail"));
        m.open(main_s("notes"));
        m.set_active_main("mail");
        m
    }

    #[test]
    fn a_float_goes_and_comes_back_with_the_card_of_its_lxapp() {
        let mut m = desktop(1200.0);
        m.open(float_of("compose", app("mail")));
        m.open(float_of(
            "picker",
            crate::SurfaceOwner::Page {
                app_id: "mail".into(),
                page_instance_id: "p1".into(),
            },
        ));
        m.open(float_of("share", app("notes")));
        assert_eq!(showing(&m), ["compose", "picker"]);
        m.set_active_main("notes");
        assert_eq!(showing(&m), ["share"], "opened in the background");
        m.set_active_main("mail");
        assert_eq!(showing(&m), ["compose", "picker"]);
    }

    #[test]
    fn a_pressed_float_stays_on_top_across_a_switch() {
        let beside = |id: &str| {
            let mut float = float_of(id, app("mail"));
            float.float.as_mut().unwrap().modal = false;
            float
        };
        let mut m = desktop(1200.0);
        for id in ["first", "second", "third"] {
            m.open(beside(id));
        }
        assert!(m.raise_float("first"));
        assert!(!m.raise_float("first"), "it is on top already");
        assert_eq!(showing(&m), ["second", "third", "first"]);
        for _ in 0..10 {
            m.set_active_main("notes");
            assert!(!m.raise_float("second"), "nobody can press it");
            m.set_active_main("mail");
        }
        assert_eq!(showing(&m), ["second", "third", "first"]);

        m.open(beside("fourth"));
        assert_eq!(showing(&m), ["second", "third", "first", "fourth"]);
        m.close("first");
        m.open(beside("first"));
        assert_eq!(showing(&m), ["second", "third", "fourth", "first"]);
    }

    #[test]
    fn a_press_buries_nothing_under_a_modal_float() {
        let mut m = desktop(1200.0);
        let float = |id: &str, modal: bool| {
            let mut float = float_of(id, app("mail"));
            float.float.as_mut().unwrap().modal = modal;
            float
        };
        m.open(float("beside", false));
        m.open(float("form", true));
        m.open(float("hint", false));
        assert!(!m.raise_float("form") && !m.raise_float("beside"));
        assert_eq!(showing(&m), ["beside", "form", "hint"]);
        m.close("form");
        assert!(m.raise_float("beside"));
        assert_eq!(showing(&m), ["hint", "beside"]);
    }

    #[test]
    fn a_web_main_shows_no_lxapps_card() {
        let mut m = desktop(1200.0);
        m.open(float_of("compose", app("mail")));
        let mut web = main_s("web");
        web.content = SurfaceContent::Browser {
            initial_url: "https://example.com".into(),
            reuse_by_url: false,
        };
        m.open(web);
        m.set_active_main("web");
        assert!(showing(&m).is_empty());
    }

    #[test]
    fn the_hosts_own_floats_stay_whatever_lxapp_shows() {
        let mut m = desktop(1200.0);
        m.open(float_of("cover", crate::SurfaceOwner::Host));
        m.set_active_main("notes");
        assert_eq!(showing(&m), ["cover"]);
    }

    #[test]
    fn what_a_hosts_page_opens_shows_over_it_whatever_lxapp_is_in_front() {
        let mut m = desktop(1200.0);
        m.open(float_of("draft", app("mail")));
        m.set_active_main("notes");
        let mut cover = float_of("cover", crate::SurfaceOwner::Host);
        cover.content = SurfaceContent::Page {
            app_id: "mail".into(),
            path: "sign-in".into(),
        };
        m.open(cover);
        m.open(float_of("confirm", app("mail")));
        assert_eq!(
            showing(&m),
            ["cover", "confirm"],
            "the older one stays under"
        );
        m.hide("cover");
        assert!(showing(&m).is_empty());
        m.show("cover");
        assert_eq!(showing(&m), ["cover", "confirm"]);
        m.close("cover");
        assert!(showing(&m).is_empty(), "they follow the card again");
        m.set_active_main("mail");
        assert_eq!(showing(&m), ["draft", "confirm"]);
    }

    #[test]
    fn an_lxapp_with_a_window_of_its_own_keeps_its_floats() {
        let mut m = desktop(1200.0);
        m.open(float_of("confirm", app("mail")));
        m.set_active_main("notes");
        m.set_own_window("editor", Some("mail"));
        m.set_own_window("editor", Some("mail"));
        assert_eq!(showing(&m), ["confirm"]);
        m.close("editor");
        assert!(showing(&m).is_empty());
    }

    #[test]
    fn a_float_of_an_lxapp_in_an_aside_shows_with_the_aside() {
        let mut m = desktop(1600.0);
        m.open(aside_s("chat", Edge::Right));
        m.open(float_of("emoji", app("chat")));
        m.open(float_of("compose", app("mail")));
        assert_eq!(showing(&m), ["emoji", "compose"]);
        m.set_active_main("notes");
        assert_eq!(showing(&m), ["emoji"]);
        m.set_active_main("mail");
        m.set_slot_collapsed(crate::SlotKind::Panel, true);
        assert_eq!(showing(&m), ["compose"]);
        m.set_slot_collapsed(crate::SlotKind::Panel, false);
        m.set_slot_maximized(crate::SlotKind::Panel, true);
        assert_eq!(showing(&m), ["emoji"], "it covers the main");
    }

    #[test]
    fn an_aside_over_a_narrow_window_takes_the_mains_float_with_it() {
        let mut m = desktop(500.0);
        m.open(float_of("compose", app("mail")));
        m.open(aside_s("chat", Edge::Right));
        assert!(showing(&m).is_empty());
        m.hide("chat");
        assert_eq!(showing(&m), ["compose"]);
    }

    #[test]
    fn where_the_graph_knows_no_card_every_float_shows() {
        let mut phone = SurfaceManager::new(390.0);
        phone.open(main_s("mail"));
        phone.open(main_s("notes"));
        phone.open(float_of("compose", app("mail")));
        phone.open(float_of("share", app("notes")));
        assert_eq!(showing(&phone), ["compose", "share"]);

        let mut embedded = SurfaceManager::new(1200.0);
        embedded.set_floats_follow_lxapps(true);
        embedded.open(float_of("compose", app("mail")));
        assert_eq!(showing(&embedded), ["compose"]);
    }
}
