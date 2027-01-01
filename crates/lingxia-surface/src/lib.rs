//! `lingxia-surface` — the platform-agnostic core of the Adaptive Surface
//! Layout model (see `docs/internal/surfaces.md` and `docs/internal/adaptive-layout.md`).
//!
//! Pure Rust, no UI: the Surface Graph, its invariants and state transitions,
//! the two-axis derivation into `DerivedLayout`, and the Host arbitration
//! pure function. Each platform skin binds the `DerivedLayout` output.

mod arbitrate;
mod content;
mod graph;
mod layout;
mod manager;
mod model;
mod presentation;
mod switcher;
mod webtag;

pub use arbitrate::{Decision, OpenOutcome, Policy, arbitrate, normalize_initial_url};
pub use content::{SlotKind, SurfaceContent};
pub use graph::SurfaceGraph;
pub use layout::PlanAsideSlot;
pub use layout::PlanUnifiedAsideSlot;
pub use layout::{
    Axis, BottomOwner, COMPACT_MAX, DEFAULT_HYSTERESIS, DerivedLayout, DevicePosture, FloatSize,
    LayoutPresentationPlan, LayoutTree, PlanAside, PlanFloat, SIDEBAR_EXPAND_MIN_FREE_WIDTH,
    SIDEBAR_EXPANDED_WIDTH, SIDEBAR_RAIL_WIDTH, SizeClass, SplitForm, SwitcherForm,
};
pub use manager::SurfaceManager;
pub use model::{
    Edge, FloatAnchor, FloatDismiss, FloatSpec, Placement, Role, Surface, SurfaceId,
    SurfaceInteraction, SurfaceOwner, SurfaceState,
};
pub use presentation::{SurfaceCapabilities, SurfaceIcon, SurfacePresentation};
pub use switcher::{
    CloseOutcome, ReplaceMainsError, SurfaceSwitcherItem, SurfaceSwitcherSnapshot,
    SwitcherContentKind,
};
pub use webtag::WebTag;

#[cfg(test)]
mod tests {
    use super::*;

    fn main_s(id: &str) -> Surface {
        Surface::lxapp(id, Role::Main, id)
    }
    fn aside_s(id: &str, edge: Edge) -> Surface {
        let mut s = Surface::lxapp(id, Role::Aside, id);
        s.placement.edge = Some(edge);
        s
    }
    fn web_aside_s(id: &str, url: &str, edge: Edge) -> Surface {
        let mut s = aside_s(id, edge);
        s.content = SurfaceContent::Browser {
            initial_url: url.to_string(),
            reuse_by_url: true,
        };
        s
    }

    fn non_reusable_web_aside_s(id: &str, url: &str, edge: Edge) -> Surface {
        let mut surface = web_aside_s(id, url, edge);
        if let SurfaceContent::Browser { reuse_by_url, .. } = &mut surface.content {
            *reuse_by_url = false;
        }
        surface
    }
    fn terminal_aside_s(id: &str, edge: Edge) -> Surface {
        let mut s = Surface::native(id, Role::Aside, "terminal");
        s.placement.edge = Some(edge);
        s
    }

    // ---- invariants & state transitions (§1.3 / §1.5) ----

    #[test]
    fn empty_graph_is_valid() {
        let g = SurfaceGraph::new();
        assert!(g.is_valid());
        assert_eq!(g.active_main_id, None);
        assert_eq!(g.focused_surface_id, None);
    }

    #[test]
    fn first_main_becomes_active_and_focused() {
        let mut g = SurfaceGraph::new();
        g.insert(main_s("home"));
        assert_eq!(g.active_main_id.as_deref(), Some("home"));
        assert_eq!(g.focused_surface_id.as_deref(), Some("home"));
        assert!(g.is_valid());
    }

    #[test]
    fn root_main_keeps_companion_graph_anchored() {
        // Construct an illegal graph directly and assert the checker catches it.
        let mut g = SurfaceGraph::new();
        g.insert(main_s("home"));
        g.insert(aside_s("assistant", Edge::Right));
        assert!(g.is_valid());
        // The first main is the stable root; ordinary close cannot remove it
        // or cascade its companions.
        assert_eq!(
            g.close("home"),
            CloseOutcome::RejectedRoot {
                surface_id: "home".into()
            }
        );
        assert_eq!(g.asides().len(), 1);
        assert_eq!(g.active_main_id.as_deref(), Some("home"));
        assert!(g.is_valid());
    }

    #[test]
    fn closing_active_main_picks_adjacent_successor() {
        let mut g = SurfaceGraph::new();
        g.insert(main_s("a"));
        g.insert(main_s("b"));
        g.insert(main_s("c"));
        g.set_active_main("b");
        g.close("b");
        // prefer the next main after the removed position.
        assert_eq!(g.active_main_id.as_deref(), Some("c"));
        assert!(g.is_valid());
    }

    #[test]
    fn modal_float_restores_focus_on_close() {
        let mut g = SurfaceGraph::new();
        g.insert(main_s("home"));
        assert_eq!(g.focused_surface_id.as_deref(), Some("home"));
        let mut modal = Surface::native("dialog", Role::Float, "confirm");
        modal.float = Some(FloatSpec {
            modal: true,
            ..Default::default()
        });
        g.insert(modal);
        g.set_focus("dialog");
        g.close("dialog");
        assert_eq!(g.focused_surface_id.as_deref(), Some("home"));
        assert!(g.is_valid());
    }

    // ---- two-axis derivation (§2 / §6) ----

    #[test]
    fn single_main_no_switcher_no_split() {
        let mut g = SurfaceGraph::new();
        g.insert(main_s("home"));
        let d = g.derive_layout(SizeClass::Regular);
        assert_eq!(d.switcher_form, SwitcherForm::None);
        assert_eq!(d.split_form, SplitForm::None);
        assert!(matches!(d.layout_tree, Some(LayoutTree::Leaf { .. })));
    }

    #[test]
    fn switcher_only_with_multiple_mains() {
        let mut g = SurfaceGraph::new();
        g.insert(main_s("a"));
        assert_eq!(
            g.derive_layout(SizeClass::Regular).switcher_form,
            SwitcherForm::None
        );
        g.insert(main_s("b"));
        assert_eq!(
            g.derive_layout(SizeClass::Regular).switcher_form,
            SwitcherForm::Sidebar
        );
    }

    #[test]
    fn aside_splits_on_expanded_fullscreen_on_compact() {
        let mut g = SurfaceGraph::new();
        g.insert(main_s("home"));
        g.insert(aside_s("assistant", Edge::Right));
        assert_eq!(
            g.derive_layout(SizeClass::Regular).split_form,
            SplitForm::Split
        );
        assert_eq!(
            g.derive_layout(SizeClass::Compact).split_form,
            SplitForm::FullScreen
        );
    }

    #[test]
    fn compact_plan_keeps_existing_aside_desired() {
        let mut g = SurfaceGraph::new();
        g.insert(main_s("home"));
        g.insert(aside_s("assistant", Edge::Right));

        let plan = g.presentation_plan(
            SizeClass::Compact,
            390.0,
            390.0,
            &crate::arbitrate::Policy::default(),
        );
        assert_eq!(plan.split_form, SplitForm::FullScreen);
        assert!(plan.asides.iter().any(|aside| aside.id == "assistant"));
        assert!(
            plan.tree
                .as_ref()
                .is_some_and(|tree| tree.surface_ids().iter().any(|id| id == "assistant"))
        );
    }

    #[test]
    fn compact_bottom_owner_stays_app() {
        let mut g = SurfaceGraph::new();
        g.insert(main_s("a"));
        // single main → app owns bottom
        assert_eq!(
            g.derive_layout(SizeClass::Compact).bottom_owner,
            BottomOwner::App
        );
        g.insert(main_s("b"));
        // compact has no separate switcher.
        assert_eq!(
            g.derive_layout(SizeClass::Compact).bottom_owner,
            BottomOwner::App
        );
    }

    #[test]
    fn canonical_layout_validates() {
        let mut g = SurfaceGraph::new();
        g.insert(main_s("a"));
        g.insert(main_s("b"));
        g.insert(aside_s("assistant", Edge::Right));
        let tree = g.canonical_layout(SizeClass::Regular).unwrap();
        tree.validate().expect("canonical tree must be valid");
        // floats never appear in the tree.
        g.insert(Surface::native("toast", Role::Float, "toast"));
        let ids = g
            .canonical_layout(SizeClass::Regular)
            .unwrap()
            .surface_ids();
        assert!(!ids.contains(&"toast".to_string()));
    }

    // ---- sizeClass breakpoints + hysteresis (single 600dp threshold) ----

    #[test]
    fn breakpoints_use_single_600dp_threshold() {
        assert_eq!(SizeClass::from_width(599.0), SizeClass::Compact);
        assert_eq!(SizeClass::from_width(600.0), SizeClass::Regular);
        assert_eq!(SizeClass::from_width(840.0), SizeClass::Regular);
        assert_eq!(SizeClass::from_width(841.0), SizeClass::Regular);
        assert_eq!(SizeClass::Compact.as_str(), "compact");
        assert_eq!(SizeClass::Regular.as_str(), "regular");
    }

    #[test]
    fn regular_holds_until_24dp_below_the_boundary_and_returns_at_it() {
        let first = |width| SizeClass::resolve(None, width, DEFAULT_HYSTERESIS);
        assert_eq!(first(599.9), SizeClass::Compact);
        assert_eq!(first(600.0), SizeClass::Regular);
        let resolve = |prev, width| SizeClass::resolve(Some(prev), width, DEFAULT_HYSTERESIS);
        assert_eq!(resolve(SizeClass::Regular, 576.0), SizeClass::Regular);
        assert_eq!(resolve(SizeClass::Regular, 575.9), SizeClass::Compact);
        assert_eq!(resolve(SizeClass::Compact, 599.9), SizeClass::Compact);
        // A 600 dp tablet back from split view.
        assert_eq!(resolve(SizeClass::Compact, 600.0), SizeClass::Regular);
    }

    #[test]
    fn reopening_live_surface_in_other_role_focuses_existing_role() {
        let mut g = SurfaceGraph::new();
        g.insert(main_s("home"));
        g.insert(aside_s("orders", Edge::Right));
        let (next, outcome) =
            arbitrate(&g, main_s("orders"), &Policy::default(), SizeClass::Regular);
        assert_eq!(outcome.decision, Decision::FocusedExistingRole);
        assert_eq!(outcome.resolved_role, Role::Aside);
        assert_eq!(next.role_of("orders"), Some(Role::Aside));
        assert_eq!(next.focused_surface_id.as_deref(), Some("orders"));
    }

    #[test]
    fn reopening_live_surface_in_other_role_takes_the_new_content() {
        let mut g = SurfaceGraph::new();
        g.insert(main_s("home"));
        g.insert(aside_s("orders", Edge::Right));
        let mut request = main_s("orders");
        let SurfaceContent::Lxapp { path, .. } = &mut request.content else {
            panic!("main_s builds an lxapp surface");
        };
        *path = Some("pages/order/index?id=7".into());
        let wanted = request.content.clone();
        let (next, _) = arbitrate(&g, request, &Policy::default(), SizeClass::Regular);
        let orders = next.get("orders").unwrap();
        assert_eq!(orders.role, Role::Aside);
        assert_eq!(orders.content, wanted);
    }

    // ---- arbitration (§3.4) ----

    #[test]
    fn same_kind_asides_join_their_slot() {
        let mut g = SurfaceGraph::new();
        g.insert(main_s("home"));
        g.insert(aside_s("a1", Edge::Right));
        // A second lxapp aside joins the ONE lxapp slot as another tab —
        // nothing is evicted, tab order = open order, newest tab is active.
        let (next, decision) = arbitrate(
            &g,
            aside_s("a2", Edge::Right),
            &Policy::default(),
            SizeClass::Regular,
        );
        assert_eq!(decision, Decision::MergedIntoTabs);
        assert!(next.get("a1").is_some());
        assert!(next.get("a2").is_some());
        let slots = next.aside_slots(SizeClass::Regular);
        assert_eq!(slots.len(), 1);
        assert_eq!(slots[0].kind, SlotKind::Panel);
        assert_eq!(slots[0].children, vec!["a1".to_string(), "a2".to_string()]);
        assert_eq!(slots[0].active_child.as_deref(), Some("a2"));
        assert!(slots[0].visible);
        assert!(next.is_valid());
    }

    #[test]
    fn slots_hide_beyond_admission_never_evict() {
        let mut next = SurfaceGraph::new();
        next.insert(main_s("home"));
        for (request, expected) in [
            (aside_s("chat", Edge::Right), Decision::Accepted),
            (
                terminal_aside_s("terminal", Edge::Bottom),
                Decision::Accepted,
            ),
            // A browser tab joins the lxapp in the ONE side panel.
            (
                web_aside_s("b1", "https://a.example", Edge::Right),
                Decision::MergedIntoTabs,
            ),
        ] {
            let (n, d) = arbitrate(&next, request, &Policy::default(), SizeClass::Regular);
            assert_eq!(d, expected);
            next = n;
        }
        // Two kinds → two slots, both admitted on regular.
        let regular = next.aside_slots(SizeClass::Regular);
        assert_eq!(regular.len(), 2);
        assert!(regular.iter().all(|slot| slot.visible));
        // Compact admits only the most recently used slot; the other stays
        // alive hidden — the graph itself never shrinks.
        let compact = next.aside_slots(SizeClass::Compact);
        assert_eq!(compact.iter().filter(|slot| slot.visible).count(), 1);
        assert!(
            compact
                .iter()
                .find(|slot| slot.visible)
                .is_some_and(|slot| slot.kind == SlotKind::Panel)
        );
        assert_eq!(next.asides().len(), 3);
        assert!(next.is_valid());
    }

    #[test]
    fn physical_admission_caps_below_the_count_ceiling() {
        // Two right-docked panel slots (an lxapp and a terminal) + a bottom
        // terminal cannot exist — one native slot — so use two right slots:
        // the side panel and a right-docked terminal, plus nothing below.
        let mut next = SurfaceGraph::new();
        next.insert(main_s("home"));
        for request in [
            aside_s("chat", Edge::Right),
            web_aside_s("b1", "https://a.example", Edge::Right),
            terminal_aside_s("terminal", Edge::Right),
        ] {
            let (n, _) = arbitrate(&next, request, &Policy::default(), SizeClass::Regular);
            next = n;
        }
        let policy = Policy::default(); // main_min 360, aside_min 240

        // Wide regular (1200): main 360 + 2×240 = 840 ≤ 1200 → both right
        // slots fit.
        let wide = next.aside_slots_admitted(SizeClass::Regular, 1200.0, &policy);
        assert_eq!(wide.iter().filter(|s| s.visible).count(), 2);

        // Narrow regular (700): the count ceiling says 2, but 360 + 240 =
        // 600 ≤ 700 fits ONE right slot.
        let narrow = next.aside_slots_admitted(SizeClass::Regular, 700.0, &policy);
        assert_eq!(
            narrow.iter().filter(|s| s.visible).count(),
            1,
            "only one right slot fits at 700pt"
        );
        // Nothing was evicted — the graph still holds all three asides.
        assert_eq!(next.asides().len(), 3);
    }

    #[test]
    fn slot_admission_uses_policy_and_true_focus_recency() {
        let mut graph = SurfaceGraph::new();
        graph.insert(main_s("home"));
        graph.insert(aside_s("chat", Edge::Right));
        graph.insert(terminal_aside_s("terminal", Edge::Right));

        // The terminal was opened last, so it initially owns Compact's one slot.
        let compact = graph.aside_slots(SizeClass::Compact);
        assert_eq!(
            compact
                .iter()
                .find(|slot| slot.visible)
                .map(|slot| slot.kind),
            Some(SlotKind::Native)
        );

        // Focusing an older slot makes it MRU without changing tab/open order.
        assert!(graph.set_focus("chat"));
        let compact = graph.aside_slots(SizeClass::Compact);
        assert_eq!(
            compact
                .iter()
                .find(|slot| slot.visible)
                .map(|slot| slot.kind),
            Some(SlotKind::Panel)
        );

        let policy = Policy {
            max_asides_regular: 1,
            ..Policy::default()
        };
        let regular = graph.aside_slots_admitted(SizeClass::Regular, 1200.0, &policy);
        assert_eq!(regular.iter().filter(|slot| slot.visible).count(), 1);
        assert_eq!(
            regular
                .iter()
                .find(|slot| slot.visible)
                .map(|slot| slot.kind),
            Some(SlotKind::Panel)
        );
    }

    #[test]
    fn physical_admission_keeps_the_most_recent_horizontal_slot() {
        let mut graph = SurfaceGraph::new();
        graph.insert(main_s("home"));
        graph.insert(aside_s("chat", Edge::Right));
        graph.insert(web_aside_s("browser", "https://example.com", Edge::Right));
        graph.insert(terminal_aside_s("terminal", Edge::Right));

        // 700 fits main + one horizontal slot. The newest slot wins, even
        // though returned slots stay in stable first-open order.
        let admitted = graph.aside_slots_admitted(SizeClass::Regular, 700.0, &Policy::default());
        let visible: Vec<_> = admitted
            .iter()
            .filter(|slot| slot.visible)
            .map(|slot| slot.kind)
            .collect();
        assert_eq!(visible, vec![SlotKind::Native]);
    }

    #[test]
    fn physical_admission_falls_back_to_an_older_fitting_slot() {
        let mut graph = SurfaceGraph::new();
        graph.insert(main_s("home"));
        let mut terminal = terminal_aside_s("terminal", Edge::Top);
        terminal.placement.edge = Some(Edge::Top);
        graph.insert(terminal);
        graph.insert(aside_s("chat", Edge::Right));

        // Narrow regular (500pt workspace): the MRU right slot cannot fit beside
        // main, so the older top overlay must be considered instead of leaving
        // the entire aside area empty.
        let admitted = graph.aside_slots_admitted(SizeClass::Regular, 500.0, &Policy::default());
        let visible: Vec<_> = admitted
            .iter()
            .filter(|slot| slot.visible)
            .map(|slot| slot.kind)
            .collect();
        assert_eq!(visible, vec![SlotKind::Native]);
    }

    #[test]
    fn web_asides_coexist_as_tabs() {
        let mut g = SurfaceGraph::new();
        g.insert(main_s("home"));
        g.insert(web_aside_s("browser-1", "https://a.example", Edge::Right));
        // A second browser aside for a DIFFERENT url coexists as another tab of
        // the one multi-tab panel (exempt from the generic aside cap), not
        // replacing the first.
        let (next, decision) = arbitrate(
            &g,
            web_aside_s("browser-2", "https://b.example", Edge::Right),
            &Policy::default(),
            SizeClass::Regular,
        );
        assert_eq!(decision, Decision::MergedIntoTabs);
        assert_eq!(decision.resolved_surface_id, "browser-2");
        assert!(next.get("browser-1").is_some());
        assert!(next.get("browser-2").is_some());
        assert_eq!(
            next.asides()
                .iter()
                .filter(|s| matches!(s.content, SurfaceContent::Browser { .. }))
                .count(),
            2
        );
        assert!(next.is_valid());
    }

    #[test]
    fn hiding_active_aside_selects_recent_visible_sibling() {
        let mut graph = SurfaceGraph::new();
        graph.insert(main_s("home"));
        graph.insert(aside_s("first", Edge::Right));
        graph.insert(aside_s("second", Edge::Right));
        graph.set_focus("first");
        graph.set_focus("second");

        assert!(graph.hide("second"));
        assert_eq!(graph.focused_surface_id.as_deref(), Some("first"));
        assert_eq!(
            graph.get("second").map(|surface| surface.state),
            Some(SurfaceState::Hidden)
        );
        let slots = graph.aside_slots(SizeClass::Regular);
        assert_eq!(slots[0].active_child.as_deref(), Some("first"));

        assert!(graph.show("second"));
        assert_eq!(graph.focused_surface_id.as_deref(), Some("second"));
        assert_eq!(
            graph.get("second").map(|surface| surface.state),
            Some(SurfaceState::Mounted)
        );
    }

    #[test]
    fn closing_active_aside_selects_recent_visible_sibling() {
        let mut graph = SurfaceGraph::new();
        graph.insert(main_s("home"));
        graph.insert(web_aside_s("first", "https://one.example", Edge::Right));
        graph.insert(web_aside_s("second", "https://two.example", Edge::Right));
        graph.set_focus("first");
        graph.set_focus("second");

        assert_eq!(
            graph.close("second"),
            CloseOutcome::Closed {
                removed: vec!["second".into()]
            }
        );
        assert_eq!(graph.focused_surface_id.as_deref(), Some("first"));
        assert_eq!(
            graph.aside_slots(SizeClass::Regular)[0]
                .active_child
                .as_deref(),
            Some("first")
        );
    }

    #[test]
    fn web_aside_dedups_by_url() {
        let mut g = SurfaceGraph::new();
        g.insert(main_s("home"));
        g.insert(web_aside_s("browser-1", "https://a.example", Edge::Right));
        // Reopening the same url focuses the existing tab instead of adding a
        // duplicate — no new surface is inserted.
        let (next, decision) = arbitrate(
            &g,
            web_aside_s("browser-2", "https://a.example", Edge::Right),
            &Policy::default(),
            SizeClass::Regular,
        );
        assert_eq!(decision, Decision::MergedIntoTabs);
        assert_eq!(decision.resolved_surface_id, "browser-1");
        assert_eq!(decision.resolved_role, Role::Aside);
        assert!(next.get("browser-1").is_some());
        assert!(next.get("browser-2").is_none());
        assert_eq!(
            next.asides()
                .iter()
                .filter(|s| matches!(s.content, SurfaceContent::Browser { .. }))
                .count(),
            1
        );
        assert!(next.is_valid());
    }

    #[test]
    fn non_reusable_web_asides_never_dedup_by_url() {
        let mut graph = SurfaceGraph::new();
        graph.insert(main_s("home"));
        graph.insert(web_aside_s("ordinary", "https://a.example", Edge::Right));

        let (graph, callback_outcome) = arbitrate(
            &graph,
            non_reusable_web_aside_s("callback", "https://a.example", Edge::Right),
            &Policy::default(),
            SizeClass::Regular,
        );
        assert_eq!(callback_outcome.resolved_surface_id, "callback");
        assert!(graph.get("ordinary").is_some());
        assert!(graph.get("callback").is_some());

        let (graph, ordinary_outcome) = arbitrate(
            &graph,
            web_aside_s("ordinary-2", "https://a.example", Edge::Right),
            &Policy::default(),
            SizeClass::Regular,
        );
        assert_eq!(ordinary_outcome.resolved_surface_id, "ordinary");
        assert!(graph.get("ordinary-2").is_none());
        assert!(graph.get("callback").is_some());
    }

    #[test]
    fn web_aside_url_key_normalizes_origin_and_empty_path_only() {
        assert_eq!(
            normalize_initial_url("HTTPS://Example.COM:443"),
            "https://example.com/"
        );
        assert_eq!(
            normalize_initial_url("https://example.com/?q=One#Top"),
            "https://example.com/?q=One#Top"
        );
        assert_ne!(
            normalize_initial_url("https://example.com/?q=One#Top"),
            normalize_initial_url("https://example.com/?q=one#Top")
        );

        let mut graph = SurfaceGraph::new();
        graph.insert(main_s("home"));
        let (graph, _) = arbitrate(
            &graph,
            web_aside_s("browser-1", "HTTPS://Example.COM:443", Edge::Right),
            &Policy::default(),
            SizeClass::Regular,
        );
        let (graph, outcome) = arbitrate(
            &graph,
            web_aside_s("browser-2", "https://example.com/", Edge::Right),
            &Policy::default(),
            SizeClass::Regular,
        );
        assert_eq!(outcome.resolved_surface_id, "browser-1");
        assert!(graph.get("browser-2").is_none());
    }

    #[test]
    fn browser_asides_never_evict_a_declared_aside() {
        let mut next = SurfaceGraph::new();
        next.insert(main_s("home"));
        next.insert(aside_s("chat", Edge::Right)); // declared lxapp aside
        // Open browser tabs beyond the aside cap (expanded=2). The declared
        // `chat` aside must survive — tabs join the side panel, nothing is
        // evicted for them.
        for (i, url) in [
            "https://a.example",
            "https://b.example",
            "https://c.example",
        ]
        .iter()
        .enumerate()
        {
            let (n, d) = arbitrate(
                &next,
                web_aside_s(&format!("b{i}"), url, Edge::Right),
                &Policy::default(),
                SizeClass::Regular,
            );
            // Every web aside joins the side panel the lxapp already opened.
            assert_eq!(d, Decision::MergedIntoTabs);
            next = n;
        }
        assert!(next.get("chat").is_some(), "declared aside must survive");
        assert_eq!(
            next.asides()
                .iter()
                .filter(|s| matches!(s.content, SurfaceContent::Browser { .. }))
                .count(),
            3
        );
        assert!(next.is_valid());
    }

    #[test]
    fn web_aside_joins_a_page_aside_in_the_side_panel() {
        let mut g = SurfaceGraph::new();
        g.insert(main_s("home"));
        g.insert(aside_s("assistant", Edge::Right));
        // A browser aside does NOT evict a declared/page aside: it becomes the
        // second tab of the one side panel, and its edge wins as the newest.
        let (next, decision) = arbitrate(
            &g,
            web_aside_s("browser-1", "https://a.example", Edge::Left),
            &Policy::default(),
            SizeClass::Regular,
        );
        assert_eq!(decision, Decision::MergedIntoTabs);
        assert!(next.get("assistant").is_some());
        assert!(next.get("browser-1").is_some());
        assert_eq!(next.asides().len(), 2);
        let slots = next.aside_slots(SizeClass::Regular);
        assert_eq!(slots.len(), 1);
        assert_eq!(slots[0].kind, SlotKind::Panel);
        assert_eq!(slots[0].edge, Some(Edge::Left));
        assert!(next.is_valid());
    }

    #[test]
    fn aside_fullscreen_fallback_on_compact() {
        let mut g = SurfaceGraph::new();
        g.insert(main_s("home"));
        let (next, decision) = arbitrate(
            &g,
            aside_s("assistant", Edge::Right),
            &Policy::default(),
            SizeClass::Compact,
        );
        assert_eq!(decision, Decision::FullScreenFallback);
        assert!(decision.overlay);
        assert_eq!(next.role_of("assistant"), Some(Role::Aside));
        assert_eq!(next.active_main_id.as_deref(), Some("home"));
        assert_eq!(
            next.presentation_plan(
                SizeClass::Compact,
                390.0,
                390.0,
                &crate::arbitrate::Policy::default()
            )
            .active_main_id
            .as_deref(),
            Some("home")
        );
        assert!(next.is_valid());
    }

    #[test]
    fn aside_without_primary_promotes_to_main() {
        // No main yet, expanded (room for asides) — an aside has nothing to
        // dock to, so it must become the main, keeping the graph valid.
        let g = SurfaceGraph::new();
        let (next, decision) = arbitrate(
            &g,
            aside_s("assistant", Edge::Right),
            &Policy::default(),
            SizeClass::Regular,
        );
        assert_eq!(decision, Decision::DowngradedRole);
        assert_eq!(next.role_of("assistant"), Some(Role::Main));
        assert!(next.is_valid());
    }

    #[test]
    fn arbitrate_is_pure_and_keeps_graph_valid() {
        let mut g = SurfaceGraph::new();
        g.insert(main_s("home"));
        let before = g.surfaces().len();
        let (next, _) = arbitrate(
            &g,
            aside_s("x", Edge::Left),
            &Policy::default(),
            SizeClass::Regular,
        );
        // original graph untouched (pure); result is valid.
        assert_eq!(g.surfaces().len(), before);
        assert!(next.is_valid());
    }

    // ---- serde round-trip (shared core <-> JSON for ui.json / FFI) ----

    #[test]
    fn surface_json_round_trip() {
        let s = aside_s("assistant", Edge::Right);
        let json = serde_json::to_string(&s).unwrap();
        let back: Surface = serde_json::from_str(&json).unwrap();
        assert_eq!(s, back);
    }

    #[test]
    fn browser_surface_json_preserves_reuse_policy_default() {
        let ordinary = web_aside_s("ordinary", "https://a.example", Edge::Right);
        let ordinary_json = serde_json::to_string(&ordinary).unwrap();
        assert!(!ordinary_json.contains("reuseByUrl"));
        assert_eq!(
            serde_json::from_str::<Surface>(&ordinary_json).unwrap(),
            ordinary
        );

        let callback = non_reusable_web_aside_s("callback", "https://a.example", Edge::Right);
        let callback_json = serde_json::to_string(&callback).unwrap();
        assert!(callback_json.contains("\"reuseByUrl\":false"));
        assert_eq!(
            serde_json::from_str::<Surface>(&callback_json).unwrap(),
            callback
        );
    }
}
