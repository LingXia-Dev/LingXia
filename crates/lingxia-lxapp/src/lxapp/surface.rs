use super::*;
use crate::LxAppDelegate;
#[cfg(feature = "webview")]
use lingxia_platform::Platform;
use lingxia_platform::traits::app_runtime::{LxAppRegionMoves, Region};
use lingxia_platform::traits::ui::{
    ManagedSurfaceProvider, ManagedSurfaceProviderDestroyRequest, ManagedSurfaceProviderRequest,
    SurfaceContent, SurfaceContentKind, SurfaceKind, SurfacePosition,
    SurfaceRequest as PlatformSurfaceRequest, SurfaceRole as PlatformSurfaceRole, WindowChrome,
};
use std::collections::HashMap;
use std::collections::HashSet;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

static SURFACE_CLOSE_OBSERVER: OnceLock<fn(&str, &str) -> bool> = OnceLock::new();
type SurfaceActiveMainObserver = fn(Option<&str>, Option<&str>) -> bool;
static SURFACE_ACTIVE_MAIN_OBSERVER: OnceLock<SurfaceActiveMainObserver> = OnceLock::new();
type SurfaceVisibilityObserver = fn(&str, bool) -> bool;
static SURFACE_VISIBILITY_OBSERVER: OnceLock<SurfaceVisibilityObserver> = OnceLock::new();
/// Observer fired when one lxapp presentation's actual viewport changes.
/// Receives that lxapp's app id.
static SURFACE_CONTEXT_OBSERVER: OnceLock<fn(&str)> = OnceLock::new();
/// The adaptive context Views and Logic `page.env` read, as JSON,
/// for one lxapp. Views are sent the same value, so both sides agree.
static SURFACE_CONTEXT_SNAPSHOT: OnceLock<fn(&str) -> Option<String>> = OnceLock::new();
static SURFACE_VIEWPORTS: OnceLock<std::sync::Mutex<HashMap<String, SurfaceViewportContext>>> =
    OnceLock::new();

#[derive(Debug, Clone, Copy)]
struct SurfaceViewportContext {
    session_id: u64,
    width: f64,
    height: f64,
    size_class: lingxia_surface::SizeClass,
}

/// The surface graph is per-WINDOW, not per-lxapp. The graph and its single
/// commit point live on a controller keyed by `window_id`; macOS/mobile are
/// single-window today (the `PRIMARY_WINDOW` entry), multi-window just adds more
/// entries to the registry.
pub(crate) struct WindowSurfaceController {
    window_id: String,
    manager: std::sync::Mutex<lingxia_surface::SurfaceManager>,
    native_declarations: std::sync::Mutex<HashMap<String, NativeSurfaceDeclaration>>,
    /// The page the host configuration declares for the lxapp of a main, by its appid.
    declared_starts: std::sync::Mutex<HashMap<String, String>>,
    managed_surface_serializers: ManagedSurfaceSerializers,
    platform: std::sync::Arc<Platform>,
    next_native_surface_id: AtomicU64,
    last_published_active_main: std::sync::Mutex<Option<String>>,
    active_main_publication_blocked: std::sync::Mutex<bool>,
    /// The lxapp shown in the lxapp aside slot when the user collapsed it.
    /// Collapsing hides that lxapp's page without any WebView detaching, so
    /// the core owes it `onHide` now and `onShow` when the slot comes back.
    collapsed_lxapp_child: std::sync::Mutex<Option<String>>,
    /// The last plan presented to the platform skin `(sequence, plan_with_zero_seq)`,
    /// so unchanged commits skip redundant `present_layout` calls without out-of-order clobber.
    last_presented_plan: std::sync::Mutex<Option<(u64, lingxia_surface::LayoutPresentationPlan)>>,
    /// The sequence of the last plan whose main the lxapps and observers were told of.
    followed_plan: std::sync::Mutex<u64>,
    /// Surfaces in the graph whose content the platform does not have yet. Locked under `manager`.
    opening: std::sync::Mutex<OpeningSurfaces>,
    front: std::sync::Mutex<Front>,
    /// Held while lxapps are told, so that they hear of changes in order.
    telling_front: std::sync::Mutex<()>,
}

/// The lxapp whose main is in front of a desktop window.
#[derive(Default)]
struct Front {
    /// `None` until the window has a main in front.
    main: Option<FrontMain>,
    /// It came to the front where nobody saw it, and hears of it when it can be seen.
    shown_later: bool,
    /// A float that only its page closes lies over the whole window.
    covered: bool,
    /// The host's window is minimized, hidden or on another desktop.
    out_of_sight: bool,
    untold: std::collections::VecDeque<FrontNews>,
}

/// `app` is `None` for a browser tab or a native main.
struct FrontMain {
    app: Option<String>,
}

enum FrontNews {
    Left(String),
    Entered(String),
    /// The window went out of sight with this lxapp in front, or came back.
    WindowSeen(String, bool),
}

/// The lxapps somebody looks at from outside the window; `None` is all of them.
static LOOKED_AT: std::sync::Mutex<Vec<Option<String>>> = std::sync::Mutex::new(Vec::new());

#[doc(hidden)]
#[must_use]
pub struct SomeoneLooksOn(Option<String>);

/// An automation run counts as someone looking at every lxapp, and an open asked for from a
/// terminal at that one: while this lives it hears `onShow` as it comes in front, though nobody
/// sees the window.
#[doc(hidden)]
pub fn someone_looks_on(appid: Option<&str>) -> SomeoneLooksOn {
    let appid = appid.map(str::to_string);
    LOOKED_AT.lock().unwrap().push(appid.clone());
    SomeoneLooksOn(appid)
}

impl Drop for SomeoneLooksOn {
    fn drop(&mut self) {
        let mut looked_at = LOOKED_AT.lock().unwrap();
        if let Some(at) = looked_at.iter().position(|it| *it == self.0) {
            looked_at.swap_remove(at);
        }
    }
}

fn is_looked_at(appid: &str) -> bool {
    let looked_at = LOOKED_AT.lock().unwrap();
    looked_at
        .iter()
        .any(|it| it.as_deref().is_none_or(|it| it == appid))
}

fn has_main_of(graph: &lingxia_surface::SurfaceGraph, app_id: &str) -> bool {
    graph.surfaces().iter().any(|surface| {
        surface.role == lingxia_surface::Role::Main && surface.content.app_id() == Some(app_id)
    })
}

impl Front {
    fn app(&self) -> Option<&String> {
        self.main.as_ref()?.app.as_ref()
    }

    /// Nobody sees `app` when it is in front.
    fn hides(&self, app: Option<&str>) -> bool {
        self.covered || self.out_of_sight && !app.is_some_and(is_looked_at)
    }

    /// Queues the entrance that waited for the window to be seen.
    fn show_if_seen(&mut self) {
        if self.shown_later && !self.hides(self.app().map(String::as_str)) {
            self.shown_later = false;
            let app = self.app().cloned();
            self.untold.extend(app.map(FrontNews::Entered));
        }
    }
}

#[derive(Default)]
struct OpeningSurfaces {
    count: usize,
    /// A commit came meanwhile and waits for them.
    held: bool,
}

/// Holds this window's commits from before a surface enters the graph until the platform has its
/// content: a skin skips a surface it does not know, and never gets an unchanged plan again.
struct Opening<'a>(&'a WindowSurfaceController);

impl Drop for Opening<'_> {
    fn drop(&mut self) {
        let due = {
            let _manager = self.0.manager.lock().unwrap();
            let mut opening = self.0.opening.lock().unwrap();
            opening.count -= 1;
            opening.count == 0 && std::mem::take(&mut opening.held)
        };
        if due {
            self.0.commit();
        }
    }
}

#[derive(Clone)]
struct NativeSurfaceDeclaration {
    surface: lingxia_surface::Surface,
    presentation: lingxia_surface::SurfacePresentation,
    /// The aside edge as declared (`start`, `end`, …), resolved each time it docks.
    declared_edge: Option<String>,
}

type ManagedSurfaceLock = futures::lock::Mutex<()>;
type ManagedSurfaceKey = (String, Option<String>);

#[derive(Default)]
struct ManagedSurfaceSerializers {
    locks: std::sync::Mutex<HashMap<ManagedSurfaceKey, std::sync::Weak<ManagedSurfaceLock>>>,
}

impl ManagedSurfaceSerializers {
    fn lock_for(
        &self,
        declaration_id: &str,
        instance_key: Option<&str>,
    ) -> Arc<ManagedSurfaceLock> {
        let key = (
            declaration_id.to_string(),
            instance_key.map(ToString::to_string),
        );
        let mut locks = self.locks.lock().unwrap();
        locks.retain(|_, lock| lock.strong_count() > 0);
        if let Some(lock) = locks.get(&key).and_then(std::sync::Weak::upgrade) {
            return lock;
        }
        let lock = Arc::new(ManagedSurfaceLock::new(()));
        locks.insert(key, Arc::downgrade(&lock));
        lock
    }
}

struct OpenNodeResult {
    surface_id: String,
    kind: SurfaceKind,
    position: SurfacePosition,
    role: lingxia_surface::Role,
    evicted: Vec<String>,
    reused: bool,
    overlay: bool,
}

#[derive(Debug, Default, PartialEq)]
struct CollapsedLxappTransition {
    /// The lxapp child hidden by a collapsed lxapp slot after this plan.
    collapsed: Option<String>,
    hide: Option<String>,
    show: Option<String>,
}

/// Page `onHide` / `onShow` owed by collapsing and restoring the lxapp aside
/// slot. Only the child that was showing is owed `onShow` on restore: a
/// restore that also switched the active child (opening or focusing another
/// app) is shown by that child's own presentation, and a closed child is owed
/// nothing.
fn collapsed_lxapp_transition(
    previous: Option<&str>,
    slot: Option<&lingxia_surface::PlanAsideSlot>,
) -> CollapsedLxappTransition {
    let collapsed = slot
        .filter(|slot| slot.collapsed)
        .and_then(|slot| slot.active_child.clone());
    if previous == collapsed.as_deref() {
        return CollapsedLxappTransition {
            collapsed,
            ..Default::default()
        };
    }
    let show = previous
        .filter(|id| {
            slot.is_some_and(|slot| !slot.collapsed && slot.active_child.as_deref() == Some(*id))
        })
        .map(str::to_string);
    CollapsedLxappTransition {
        hide: collapsed.clone(),
        collapsed,
        show,
    }
}

/// A desktop's window, and not a phone the Runner shows on one.
fn is_desktop_window(platform: &Platform) -> bool {
    platform.capabilities().presentation.host_drives_switcher
        && host_class::host_class() == host_class::HostClass::Desktop
}

/// The lxapp the main `id` shows; `None` for a browser or native main.
fn lxapp_shown_by_main(window: &lingxia_surface::SurfaceManager, id: &str) -> Option<String> {
    let surface = window
        .graph()
        .get(id)
        .filter(|surface| surface.role == lingxia_surface::Role::Main)?;
    match &surface.content {
        lingxia_surface::SurfaceContent::Lxapp { app_id, .. }
        | lingxia_surface::SurfaceContent::Page { app_id, .. } => Some(app_id.clone()),
        _ => None,
    }
}

fn previous_main_for_visibility<'a>(
    plan: &lingxia_surface::LayoutPresentationPlan,
    previous: Option<&'a str>,
) -> Option<&'a str> {
    previous.filter(|id| plan.mains.iter().any(|main| main == id))
}

fn managed_provider_for_surface(surface: &lingxia_surface::Surface) -> ManagedSurfaceProvider {
    match surface.content.native_identity() {
        Some((capability, instance_key)) => ManagedSurfaceProvider::Native {
            capability: capability.to_string(),
            instance_key: instance_key.map(str::to_string),
        },
        None => ManagedSurfaceProvider::Declared,
    }
}

static WINDOW_CONTROLLERS: OnceLock<
    std::sync::Mutex<HashMap<String, std::sync::Arc<WindowSurfaceController>>>,
> = OnceLock::new();
pub(crate) const PRIMARY_WINDOW: &str = "primary";

/// Get-or-create the controller for a window. On first use of a window id we
/// clone the runtime handle and seed a fresh `SurfaceManager` for that window's
/// graph.
/// Slot kind named by a shell control ("lxapp" / "browser" / "native").
/// A slot kind from its API spelling. `lxapp` and `browser` name the side
/// panel they merged into, for callers written against the three-slot model.
fn shell_slot_kind(kind: &str) -> Option<lingxia_surface::SlotKind> {
    match kind.trim() {
        "panel" | "lxapp" | "browser" => Some(lingxia_surface::SlotKind::Panel),
        "native" => Some(lingxia_surface::SlotKind::Native),
        _ => None,
    }
}

pub(crate) fn window_controller(
    window_id: &str,
    runtime: &std::sync::Arc<Platform>,
) -> std::sync::Arc<WindowSurfaceController> {
    let registry = WINDOW_CONTROLLERS.get_or_init(|| std::sync::Mutex::new(HashMap::new()));
    let mut map = registry.lock().unwrap();
    map.entry(window_id.to_string())
        .or_insert_with(|| {
            std::sync::Arc::new(WindowSurfaceController {
                window_id: window_id.to_string(),
                manager: std::sync::Mutex::new(lingxia_surface::SurfaceManager::new(700.0)),
                native_declarations: std::sync::Mutex::new(HashMap::new()),
                declared_starts: Default::default(),
                managed_surface_serializers: ManagedSurfaceSerializers::default(),
                platform: runtime.clone(),
                next_native_surface_id: AtomicU64::new(1),
                last_published_active_main: std::sync::Mutex::new(None),
                active_main_publication_blocked: std::sync::Mutex::new(false),
                collapsed_lxapp_child: std::sync::Mutex::new(None),
                last_presented_plan: std::sync::Mutex::new(None),
                followed_plan: std::sync::Mutex::new(0),
                opening: Default::default(),
                front: Default::default(),
                telling_front: Default::default(),
            })
        })
        .clone()
}

impl WindowSurfaceController {
    pub(crate) fn size_class(&self) -> lingxia_surface::SizeClass {
        self.manager.lock().unwrap().size_class()
    }

    async fn open_managed_native_surface(
        &self,
        declaration_id: &str,
        instance_key: Option<&str>,
        requested_role: Option<SurfaceRole>,
        requested_edge: Option<&str>,
    ) -> Result<ManagedNativeSurface, lingxia_error::Error> {
        let declaration_id = declaration_id.trim();
        let instance_key = instance_key.map(str::trim).filter(|key| !key.is_empty());
        // Provider creation is asynchronous. Serialize the full
        // resolve/ensure/register sequence per public declaration identity so
        // concurrent opens cannot allocate duplicate keyed workspaces.
        let open_lock = self
            .managed_surface_serializers
            .lock_for(declaration_id, instance_key);
        let _open_guard = open_lock.lock().await;
        let requested_edge = requested_edge.map(parse_surface_edge).transpose()?;
        let declaration = self
            .native_declarations
            .lock()
            .unwrap()
            .get(declaration_id)
            .cloned()
            .ok_or_else(|| {
                lingxia_error::Error::not_found(format!(
                    "unknown declared native surface: {declaration_id}"
                ))
            })?;
        let capability = declaration
            .surface
            .content
            .native_identity()
            .map(|(capability, _)| capability.to_string())
            .ok_or_else(|| {
                lingxia_error::Error::invalid_arg(format!(
                    "surface '{declaration_id}' does not use a native provider"
                ))
            })?;
        let (surface, presentation) = {
            let manager = self.manager.lock().unwrap();
            let existing = if instance_key.is_none() {
                manager.graph().get(declaration_id)
            } else {
                manager.graph().surfaces().iter().find(|surface| {
                    surface.content.native_identity() == Some((capability.as_str(), instance_key))
                })
            };
            if let Some(existing) = existing {
                let mut surface = existing.clone();
                surface.state = lingxia_surface::SurfaceState::Mounted;
                if let Some(role) = requested_role {
                    if manager.graph().is_root_main(&surface.id)
                        && role != lingxia_surface::Role::Main
                    {
                        return Err(lingxia_error::Error::invalid_state(
                            "the stable root main surface cannot change role",
                        )
                        .with_reason("rootSurfaceLocked"));
                    }
                    surface.role = role;
                    if surface.role != lingxia_surface::Role::Aside {
                        surface.placement.edge = None;
                    }
                }
                if surface.role == lingxia_surface::Role::Aside
                    && let Some(edge) = requested_edge
                {
                    surface.placement.edge = Some(edge);
                }
                (surface, None)
            } else {
                let sequence = instance_key
                    .map(|_| self.next_native_surface_id.fetch_add(1, Ordering::Relaxed));
                let (surface, presentation) = instantiate_native_declaration(
                    declaration,
                    &capability,
                    instance_key,
                    sequence,
                    requested_role,
                    requested_edge,
                );
                (surface, Some(presentation))
            }
        };
        if requested_edge.is_some() && surface.role != lingxia_surface::Role::Aside {
            return Err(lingxia_error::Error::invalid_arg(
                "edge is only valid for an aside surface",
            ));
        }
        let platform_role = match surface.role {
            lingxia_surface::Role::Main => PlatformSurfaceRole::Main,
            lingxia_surface::Role::Aside => PlatformSurfaceRole::Aside,
            lingxia_surface::Role::Float => {
                return Err(lingxia_error::Error::not_supported(
                    "native float surfaces do not support instances",
                ));
            }
        };
        let edge = surface.placement.edge.map(surface_edge_name);
        self.platform
            .ensure_managed_surface_provider(ManagedSurfaceProviderRequest {
                surface_id: surface.id.clone(),
                provider: ManagedSurfaceProvider::Native {
                    capability: capability.clone(),
                    instance_key: instance_key.map(str::to_string),
                },
                role: Some(platform_role),
                edge: edge.map(str::to_string),
            })
            .await?;
        {
            let mut manager = self.manager.lock().unwrap();
            manager.open(surface.clone());
            if let Some(presentation) = presentation {
                manager.set_presentation(&surface.id, presentation);
            }
            if surface.role == lingxia_surface::Role::Main {
                manager.set_active_main(&surface.id);
            }
        }
        if surface.role == lingxia_surface::Role::Main {
            *self.active_main_publication_blocked.lock().unwrap() = false;
        }
        self.commit();
        Ok(ManagedNativeSurface {
            surface_id: surface.id,
            role: surface.role,
        })
    }

    /// THE single commit point for this window's graph mutations: re-derive the
    /// `DerivedLayout` and hand it to the platform skin to reconcile. Platforms
    /// without `present_layout` return `NotSupported`, treated as a successful
    /// no-op here. Other presentation failures leave active-main publication
    /// pending so a later successful commit can reconcile observers. The manager
    /// lock is scoped to the `derive` call and dropped before `present_layout`,
    /// so the lock is never held across the outbound call.
    fn commit(&self) -> bool {
        let (plan, needs_present) = {
            let mut manager = self.manager.lock().unwrap();
            {
                let mut opening = self.opening.lock().unwrap();
                if opening.count > 0 {
                    opening.held = true;
                    return true;
                }
            }
            // Asked each time: the Runner turns from a desktop into a phone and back.
            manager.set_floats_follow_lxapps(
                host_class::host_class() == host_class::HostClass::Desktop,
            );
            let mut preview = manager.presentation_plan();
            let presented = self.last_presented_plan.lock().unwrap();
            match presented.as_ref() {
                Some((seq, last)) if *last == preview => {
                    preview.sequence = *seq;
                    (preview, false)
                }
                _ => (manager.commit_plan(), true),
            }
        };
        if needs_present {
            match self.platform.present_layout(&self.window_id, &plan) {
                Ok(()) => {}
                Err(err) if err.is(lingxia_error::code::NOT_SUPPORTED) => {}
                Err(_) => return false,
            }
            let seq = plan.sequence;
            let mut presented = plan.clone();
            presented.sequence = 0;
            let mut last = self.last_presented_plan.lock().unwrap();
            if last
                .as_ref()
                .is_none_or(|(last_seq, _)| plan.supersedes(*last_seq))
            {
                *last = Some((seq, presented));
            }
        }
        // One overtaken on its way to the screen would tell of a main that is no longer in front.
        let mut followed = self.followed_plan.lock().unwrap();
        if !plan.supersedes(*followed) {
            return true;
        }
        *followed = plan.sequence;
        self.publish_collapsed_lxapp_visibility(&plan);
        if *self.active_main_publication_blocked.lock().unwrap() {
            return true;
        }
        self.follow_front(&plan);
        let current = plan.active_main_id.clone();
        let previous = {
            let mut published = self.last_published_active_main.lock().unwrap();
            if *published == current {
                return true;
            }
            std::mem::replace(&mut *published, current.clone())
        };
        drop(followed);
        // On a desktop the active main is what the user sees: whatever moved
        // it (a reopen, a close's successor, the switcher), its lxapp is current.
        if self
            .platform
            .capabilities()
            .presentation
            .host_drives_switcher
            && let Some(lxapps) = get_lxapps_manager()
        {
            let shown = current
                .as_deref()
                .and_then(|id| lxapp_shown_by_main(&self.manager.lock().unwrap(), id));
            if let Some(app_id) = shown {
                lxapps.make_current(&app_id);
            }
        }
        if let Some(observer) = SURFACE_ACTIVE_MAIN_OBSERVER.get() {
            // A role migration can remove the previous active id from `mains`
            // while keeping that same surface mounted as an aside. Do not let
            // the old main-deactivation notification hide its reused handle.
            let previous = previous_main_for_visibility(&plan, previous.as_deref());
            let _ = observer(previous, current.as_deref());
        }
        true
    }

    /// Tells the lxapps that a desktop window's main changed, whoever changed it.
    fn follow_front(&self, plan: &lingxia_surface::LayoutPresentationPlan) {
        let Some(main) = plan
            .active_main_id
            .as_deref()
            .filter(|_| is_desktop_window(&self.platform))
        else {
            return;
        };
        {
            let manager = self.manager.lock().unwrap();
            let graph = manager.graph();
            let app = lxapp_shown_by_main(&manager, main);
            let mut front = self.front.lock().unwrap();
            front.covered = plan.floats.iter().any(|float| {
                float.visible
                    && float.modal
                    && !float.close_button
                    && float.dismiss == lingxia_surface::FloatDismiss::Manual
                    && graph
                        .get(&float.id)
                        .is_some_and(|it| it.owner == lingxia_surface::SurfaceOwner::Host)
            });
            if front.main.is_none() || front.app() != app.as_ref() {
                // One that closed or moved into the side panel was not left behind.
                let left = front.app().cloned().filter(|app| has_main_of(graph, app));
                front.untold.extend(left.map(FrontNews::Left));
                front.main = Some(FrontMain { app });
                front.shown_later = true;
            }
            front.show_if_seen();
        }
        self.tell_front_soon();
    }

    /// The host's window came into sight or left it. `false` when it has no main in front, so
    /// that nobody was told.
    fn window_seen(&self, seen: bool) -> bool {
        {
            let mut front = self.front.lock().unwrap();
            let changed = std::mem::replace(&mut front.out_of_sight, !seen) == seen;
            if front.main.is_none() {
                return false;
            }
            if changed && !front.shown_later {
                let app = front.app().cloned();
                front
                    .untold
                    .extend(app.map(|app| FrontNews::WindowSeen(app, seen)));
            }
            front.show_if_seen();
        }
        self.tell_front_soon();
        true
    }

    /// Nobody can see `app` come in front now: [`Self::tell_front`] tells it when somebody can.
    fn hides_entrance_of(&self, app: &str) -> bool {
        let front = self.front.lock().unwrap();
        let is_there = !front.shown_later && front.app().is_some_and(|it| it == app);
        // The first main of a start is told at once.
        front.main.is_some() && !is_there && front.hides(Some(app))
    }

    /// Off the caller's path: a commit and a host's report both come on the UI thread.
    fn tell_front_soon(&self) {
        if self.front.lock().unwrap().untold.is_empty() {
            return;
        }
        let (window_id, platform) = (self.window_id.clone(), self.platform.clone());
        std::mem::drop(crate::executor::spawn(async move {
            window_controller(&window_id, &platform).tell_front();
        }));
    }

    fn tell_front(&self) {
        let _in_order = self.telling_front.lock().unwrap();
        loop {
            let next = self.front.lock().unwrap().untold.pop_front();
            match next {
                None => return,
                Some(FrontNews::Left(app)) => {
                    if let Some(app) = try_get(&app) {
                        app.leave_front();
                    }
                }
                Some(FrontNews::Entered(app)) => {
                    if let Some(app) = try_get(&app) {
                        app.enter_front();
                    }
                }
                Some(FrontNews::WindowSeen(app, seen)) => {
                    let _ = crate::lxapp::notify_lxapp_host_visibility(&app, seen);
                    crate::lxapp::notify_current_page_host_visibility(&app, seen);
                }
            }
        }
    }

    /// Collapsing hides the lxapp aside without detaching its WebView, so the
    /// page visibility events come from here; see `collapsed_lxapp_transition`.
    fn publish_collapsed_lxapp_visibility(&self, plan: &lingxia_surface::LayoutPresentationPlan) {
        let transition = {
            let mut guard = self.collapsed_lxapp_child.lock().unwrap();
            let slot = plan
                .aside_slots
                .iter()
                .find(|slot| slot.kind == lingxia_surface::SlotKind::Panel);
            let transition = collapsed_lxapp_transition(guard.as_deref(), slot);
            *guard = transition.collapsed.clone();
            transition
        };
        let app_of = |id: Option<String>| {
            let id = id?;
            let manager = self.manager.lock().unwrap();
            match manager.graph().get(&id).map(|surface| &surface.content) {
                Some(lingxia_surface::SurfaceContent::Lxapp { app_id, .. }) => Some(app_id.clone()),
                _ => None,
            }
        };
        let changes: Vec<(String, bool)> = app_of(transition.hide)
            .map(|app_id| (app_id, false))
            .into_iter()
            .chain(app_of(transition.show).map(|app_id| (app_id, true)))
            .collect();
        if changes.is_empty() {
            return;
        }
        // Off the commit path: commits run under shell callbacks that may hold
        // lxapp state, and page dispatch takes it.
        std::mem::drop(crate::executor::spawn(async move {
            for (app_id, visible) in changes {
                notify_current_page_host_visibility(&app_id, visible);
            }
        }));
    }

    /// Take before [`Self::open_node`]; drop once the platform has the surface's content.
    fn opening(&self) -> Opening<'_> {
        let _manager = self.manager.lock().unwrap();
        self.opening.lock().unwrap().count += 1;
        Opening(self)
    }

    /// Mirror an opened surface into the core graph and read back the arbitrated
    /// presentation params + the set of surfaces the core evicted to make room.
    /// Does NOT commit: `open_surface` must render the new content between this
    /// mutation and the commit. Returns
    /// `(present_kind, present_position, present_role, evicted)`.
    fn open_node(
        &self,
        node: lingxia_surface::Surface,
        requested_position: SurfacePosition,
    ) -> OpenNodeResult {
        let requested_id = node.id.clone();
        let mut present_kind = match node.role {
            lingxia_surface::Role::Main => SurfaceKind::Window,
            _ => SurfaceKind::Overlay,
        };
        let mut present_position = requested_position;
        let mut present_role = lingxia_surface::Role::Main;
        let mut manager = self.manager.lock().unwrap();
        let before: HashSet<String> = manager
            .graph()
            .surfaces()
            .iter()
            .map(|s| s.id.clone())
            .collect();
        let outcome = manager.open(node);
        let resolved_id = outcome.resolved_surface_id;
        if let Some(role) = manager.graph().role_of(&resolved_id) {
            let edge = manager
                .graph()
                .get(&resolved_id)
                .and_then(|s| s.placement.edge);
            (present_kind, present_position) =
                present_params_for_role(role, edge, requested_position);
            present_role = role;
        }
        let after: HashSet<String> = manager
            .graph()
            .surfaces()
            .iter()
            .map(|s| s.id.clone())
            .collect();
        let evicted = before
            .into_iter()
            .filter(|prev| prev != &resolved_id && !after.contains(prev))
            .collect();
        OpenNodeResult {
            reused: resolved_id != requested_id,
            surface_id: resolved_id,
            kind: present_kind,
            position: present_position,
            role: present_role,
            evicted,
            overlay: outcome.overlay,
        }
    }

    /// The lxapp's window `id`, which no graph holds, is on screen or no longer is.
    fn set_own_window(&self, id: &str, app_id: Option<&str>) {
        let plan_changed = {
            let mut manager = self.manager.lock().unwrap();
            let before = manager.presentation_plan();
            manager.set_own_window(id, app_id);
            before != manager.presentation_plan()
        };
        if plan_changed {
            self.commit();
        }
    }

    fn close(&self, id: &str, reason: &str) -> lingxia_surface::CloseOutcome {
        let before = self.manager.lock().unwrap().graph().active_main_id.clone();
        let outcome = self.close_deferred(id, reason);
        let active_changed = self.manager.lock().unwrap().graph().active_main_id != before;
        if active_changed {
            *self.active_main_publication_blocked.lock().unwrap() = false;
        }
        self.commit();
        outcome
    }

    fn close_deferred(&self, id: &str, reason: &str) -> lingxia_surface::CloseOutcome {
        let (outcome, active_changed) = {
            let mut manager = self.manager.lock().unwrap();
            let before = manager.graph().active_main_id.clone();
            let outcome = manager.close(id);
            let changed = manager.graph().active_main_id != before;
            (outcome, changed)
        };
        if active_changed {
            *self.active_main_publication_blocked.lock().unwrap() = true;
        }
        for removed in outcome.removed() {
            notify_surface_close_observer(removed, reason);
        }
        outcome
    }

    fn close_other_mains(&self, keeping: &str) -> Vec<String> {
        let removed = self.manager.lock().unwrap().close_other_mains(keeping);
        if !removed.is_empty() {
            for surface_id in &removed {
                notify_surface_close_observer(surface_id, "user");
            }
            self.commit();
        }
        removed
    }

    fn close_mains_after(&self, surface_id: &str) -> Vec<String> {
        let removed = self.manager.lock().unwrap().close_mains_after(surface_id);
        if !removed.is_empty() {
            for surface_id in &removed {
                notify_surface_close_observer(surface_id, "user");
            }
            self.commit();
        }
        removed
    }

    /// Remove every non-root surface presenting `app_id`, in one commit.
    fn close_surfaces_presenting(&self, app_id: &str, reason: &str) -> Vec<String> {
        let ids: Vec<String> = {
            let manager = self.manager.lock().unwrap();
            let graph = manager.graph();
            graph
                .surfaces()
                .iter()
                .filter(|surface| !graph.is_root_main(&surface.id))
                .filter(|surface| match &surface.content {
                    lingxia_surface::SurfaceContent::Lxapp { app_id: id, .. }
                    | lingxia_surface::SurfaceContent::Page { app_id: id, .. } => id == app_id,
                    _ => false,
                })
                .map(|surface| surface.id.clone())
                .collect()
        };
        if ids.is_empty() {
            return ids;
        }
        let before = self.manager.lock().unwrap().graph().active_main_id.clone();
        let mut removed = Vec::new();
        for id in &ids {
            removed.extend(self.close_deferred(id, reason).into_removed());
        }
        if self.manager.lock().unwrap().graph().active_main_id != before {
            *self.active_main_publication_blocked.lock().unwrap() = false;
        }
        self.commit();
        removed
    }

    fn contains(&self, id: &str) -> bool {
        self.manager.lock().unwrap().graph().get(id).is_some()
    }

    fn is_root_main(&self, id: &str) -> bool {
        self.manager.lock().unwrap().graph().is_root_main(id)
    }

    fn show_surface(&self, app_id: &str, id: &str) -> Result<(), lingxia_error::Error> {
        {
            let manager = self.manager.lock().unwrap();
            if manager.graph().get(id).is_none() {
                return Err(lingxia_error::Error::invalid_arg(format!(
                    "unknown surface: {id}"
                )));
            }
        }
        self.platform.show_surface(app_id, id)?;
        if !self.manager.lock().unwrap().show(id) {
            let _ = self.platform.hide_surface(app_id, id);
            return Err(lingxia_error::Error::invalid_arg(format!(
                "unknown surface: {id}"
            )));
        }
        self.commit();
        Ok(())
    }

    fn hide_surface(&self, app_id: &str, id: &str) -> Result<(), lingxia_error::Error> {
        {
            let manager = self.manager.lock().unwrap();
            if manager.graph().role_of(id) == Some(lingxia_surface::Role::Main) {
                return Err(lingxia_error::Error::not_supported(
                    "a main surface cannot be hidden",
                ));
            }
            if manager.graph().get(id).is_none() {
                return Err(lingxia_error::Error::invalid_arg(format!(
                    "unknown surface: {id}"
                )));
            }
        }
        self.platform.hide_surface(app_id, id)?;
        if self.manager.lock().unwrap().hide(id) {
            self.commit();
        }
        Ok(())
    }

    async fn set_managed_surface_visible(
        &self,
        id: &str,
        visible: bool,
        role: Option<SurfaceRole>,
        edge: Option<&str>,
    ) -> Result<(), lingxia_error::Error> {
        // Provider creation is asynchronous. Serialize it with close for this
        // concrete surface id so close cannot destroy the provider between the
        // ensure and the graph mutation and leave a mounted dead reference.
        let lifecycle_lock = self.managed_surface_serializers.lock_for(id, None);
        let _lifecycle_guard = lifecycle_lock.lock().await;
        let parsed_edge = edge.map(parse_surface_edge).transpose()?;
        let (current_role, is_root_main, provider) = {
            let manager = self.manager.lock().unwrap();
            let provider = manager
                .graph()
                .get(id)
                .map(managed_provider_for_surface)
                .unwrap_or(ManagedSurfaceProvider::Declared);
            (
                manager.graph().role_of(id),
                manager.graph().is_root_main(id),
                provider,
            )
        };
        if is_root_main && role.is_some_and(|role| role != lingxia_surface::Role::Main) {
            return Err(lingxia_error::Error::invalid_state(
                "the stable root main surface cannot change role",
            )
            .with_reason("rootSurfaceLocked"));
        }
        let effective_role = role.or(current_role);
        if parsed_edge.is_some()
            && effective_role.is_some_and(|role| role != lingxia_surface::Role::Aside)
        {
            return Err(lingxia_error::Error::invalid_arg(
                "edge is only valid for an aside surface",
            ));
        }
        if visible {
            self.platform
                .ensure_managed_surface_provider(ManagedSurfaceProviderRequest {
                    surface_id: id.to_string(),
                    provider,
                    role: effective_role.map(Into::into),
                    edge: edge.map(str::to_string),
                })
                .await?;
        }
        let changed = {
            let mut manager = self.manager.lock().unwrap();
            if visible {
                if (role.is_some() || parsed_edge.is_some())
                    && let Some(mut surface) = manager.graph().get(id).cloned()
                {
                    if let Some(role) = role {
                        surface.role = if manager.graph().is_root_main(id) {
                            lingxia_surface::Role::Main
                        } else {
                            role
                        };
                        if surface.role != lingxia_surface::Role::Aside {
                            surface.placement.edge = None;
                        }
                    }
                    if surface.role == lingxia_surface::Role::Aside
                        && let Some(edge) = parsed_edge
                    {
                        surface.placement.edge = Some(edge);
                    }
                    manager.open(surface);
                }
                manager.show(id)
            } else {
                manager.hide(id)
            }
        };
        if changed {
            self.commit();
        }
        Ok(())
    }

    async fn close_managed_surface(
        &self,
        id: &str,
        role: Option<SurfaceRole>,
    ) -> Result<(), lingxia_error::Error> {
        let lifecycle_lock = self.managed_surface_serializers.lock_for(id, None);
        let _lifecycle_guard = lifecycle_lock.lock().await;
        let (provider, current_role) = {
            let manager = self.manager.lock().unwrap();
            let surface = manager.graph().get(id);
            (
                surface
                    .map(managed_provider_for_surface)
                    .unwrap_or(ManagedSurfaceProvider::Declared),
                surface.map(|surface| surface.role),
            )
        };
        let role = current_role.or(role);
        let outcome = self.close_deferred(id, "programmatic");
        match outcome {
            lingxia_surface::CloseOutcome::Closed { .. } => {
                self.commit();
            }
            lingxia_surface::CloseOutcome::RejectedRoot { .. } => {
                return Err(lingxia_error::Error::invalid_state(
                    "the stable root main surface cannot be closed",
                )
                .with_reason("rootSurfaceLocked"));
            }
            lingxia_surface::CloseOutcome::NotFound => {
                return Err(lingxia_error::Error::invalid_arg(format!(
                    "unknown surface: {id}"
                )));
            }
        }
        let destroy_result = self
            .platform
            .destroy_managed_surface_provider(ManagedSurfaceProviderDestroyRequest {
                surface_id: id.to_string(),
                provider,
                role: role.map(Into::into),
            })
            .await;
        // Platforms normally activate the successor during provider teardown
        // and call set_active_main_surface, which unblocks publication. Treat
        // provider completion as the fallback barrier so a missing callback or
        // teardown error cannot suppress the new active main indefinitely.
        let publication_was_blocked = {
            let mut blocked = self.active_main_publication_blocked.lock().unwrap();
            std::mem::replace(&mut *blocked, false)
        };
        if publication_was_blocked {
            self.commit();
        }
        destroy_result?;
        Ok(())
    }

    fn surface_presentation(&self, id: &str) -> Option<&'static str> {
        let plan = self.manager.lock().unwrap().presentation_plan();
        if plan.floats.iter().any(|surface| surface.id == id) {
            return Some("popover");
        }
        plan.aside_slots
            .iter()
            .find(|slot| slot.children.iter().any(|child| child == id))
            .map(|slot| if slot.overlay { "overlay" } else { "dock" })
    }

    fn managed_surface_role(&self, id: &str) -> Option<SurfaceRole> {
        self.manager.lock().unwrap().graph().role_of(id)
    }

    fn surface_content(&self, id: &str) -> Option<lingxia_surface::SurfaceContent> {
        self.manager
            .lock()
            .unwrap()
            .graph()
            .get(id)
            .map(|surface| surface.content.clone())
    }

    fn native_declaration_capability(&self, declaration_id: &str) -> Option<String> {
        self.native_declarations
            .lock()
            .unwrap()
            .get(declaration_id)
            .and_then(|declaration| {
                declaration
                    .surface
                    .content
                    .native_identity()
                    .map(|(capability, _)| capability.to_string())
            })
    }

    /// The declaration a keyed native instance was made from.
    fn native_declaration_for_capability(&self, capability: &str) -> Option<String> {
        let declarations = self.native_declarations.lock().unwrap();
        let mut ids: Vec<&String> = declarations
            .iter()
            .filter(|(_, declaration)| {
                declaration
                    .surface
                    .content
                    .native_identity()
                    .is_some_and(|(cap, _)| cap == capability)
            })
            .map(|(id, _)| id)
            .collect();
        ids.sort();
        ids.first().map(|id| id.to_string())
    }

    fn native_instance_surface_id(&self, capability: &str, key: &str) -> Option<String> {
        self.manager
            .lock()
            .unwrap()
            .graph()
            .surfaces()
            .iter()
            .find(|surface| surface.content.native_identity() == Some((capability, Some(key))))
            .map(|surface| surface.id.clone())
    }

    fn managed_surface_visible(&self, id: &str) -> Option<bool> {
        let manager = self.manager.lock().unwrap();
        let graph = manager.graph();
        let surface = graph.get(id)?;
        Some(match surface.role {
            lingxia_surface::Role::Main => graph.active_main_id.as_deref() == Some(id),
            lingxia_surface::Role::Aside | lingxia_surface::Role::Float => {
                surface.state == lingxia_surface::SurfaceState::Mounted
            }
        })
    }

    /// Whether an lxapp off screen took the float `id` with it.
    #[cfg(feature = "webview")]
    fn is_float_hidden(&self, id: &str) -> bool {
        let plan = self.manager.lock().unwrap().presentation_plan();
        plan.floats
            .iter()
            .any(|float| float.id == id && !float.visible)
    }

    /// The front-most float of the host's own on screen: a cover, a sheet or a drawer.
    #[cfg(feature = "webview")]
    fn host_float_in_front(&self) -> Option<String> {
        let manager = self.manager.lock().unwrap();
        let plan = manager.presentation_plan();
        let of_host = |id: &str| {
            manager
                .graph()
                .get(id)
                .is_some_and(|it| it.owner == lingxia_surface::SurfaceOwner::Host)
        };
        let mut floats = plan.floats.into_iter().rev();
        floats
            .find(|float| float.visible && of_host(&float.id))
            .map(|float| float.id)
    }

    /// Mirror a host-declared aside into the core graph, seeding the root `main`
    /// if absent so the aside has a primary to dock to, and commit.
    fn register_host_aside(
        &self,
        surface_id: &str,
        content: lingxia_surface::SurfaceContent,
        edge: &str,
        root_main: lingxia_surface::Surface,
    ) {
        if is_registered_owner(&root_main.id) || content.app_id().is_some_and(is_registered_owner) {
            return;
        }
        let node = host_aside_node(surface_id, content, edge);
        {
            let mut manager = self.manager.lock().unwrap();
            if manager.graph().mains().is_empty() {
                manager.open(root_main);
            }
            let _ = manager.open(node);
        }
        self.commit();
    }

    fn register_native_aside_declaration(&self, surface_id: &str, capability: &str, edge: &str) {
        let surface = host_aside_node(
            surface_id,
            lingxia_surface::SurfaceContent::Native {
                capability: capability.to_string(),
                instance_key: None,
            },
            edge,
        );
        self.native_declarations.lock().unwrap().insert(
            surface_id.to_string(),
            NativeSurfaceDeclaration {
                presentation: lingxia_surface::SurfacePresentation::for_content(&surface.content),
                surface,
                declared_edge: Some(edge.to_string()),
            },
        );
    }

    /// Make `app_id`'s main the active (primary) main, seeding its root `main`
    /// into the graph first if it isn't a node yet, then commit. The commit
    /// rebuilds the plan with the new `activeMainId` and pushes `present_layout`,
    /// so the skin reconciler drives the actual switch. Idempotent: when the
    /// node already exists and is already active, `set_active_main` does not
    /// change state, but we still commit so a reconciler that missed the
    /// (already-correct) plan can re-converge — the reconciler is itself a no-op
    /// when the target main is already attached.
    fn set_active_main(&self, app_id: &str, title: &str, root_main: lingxia_surface::Surface) {
        {
            let mut manager = self.manager.lock().unwrap();
            // A tab's appid may not be a graph node yet (the main is seeded lazily
            // by set_width / register_host_aside). Seed it before switching, else
            // set_active_main silently no-ops on an unknown id.
            if manager.graph().role_of(app_id).is_none() {
                let mut presentation = lxapp_workspace_presentation(&root_main.content);
                presentation.automatic_title = Some(title.to_string());
                // The first main remains the stable, non-closable root by graph
                // identity. Later lxapps are ordinary workspaces and must expose
                // lifecycle controls in the platform switcher.
                let _ = manager.open_main(root_main, presentation);
            } else {
                manager.update_automatic_title(app_id, Some(title));
            }
            manager.set_active_main(app_id);
        }
        *self.active_main_publication_blocked.lock().unwrap() = false;
        self.commit();
    }

    /// Move a live lxapp aside into the main switcher as the active main, in
    /// one commit. The main node is keyed by app id, like every lxapp main.
    fn promote_aside_to_main(
        &self,
        surface_id: &str,
        title: &str,
        main: lingxia_surface::Surface,
    ) -> bool {
        let main_id = main.id.clone();
        let promoted = {
            let mut manager = self.manager.lock().unwrap();
            if manager.graph().role_of(surface_id) != Some(lingxia_surface::Role::Aside) {
                return false;
            }
            let mut presentation = lxapp_workspace_presentation(&main.content);
            presentation.automatic_title = Some(title.to_string());
            if surface_id == main_id {
                manager.promote_aside_to_main(surface_id, presentation)
            } else {
                matches!(
                    manager.close(surface_id),
                    lingxia_surface::CloseOutcome::Closed { .. }
                ) && manager.open_main(main, presentation).is_ok()
            }
        };
        if !promoted {
            return false;
        }
        if surface_id != main_id {
            notify_surface_close_observer(surface_id, "user");
        }
        *self.active_main_publication_blocked.lock().unwrap() = false;
        self.commit();
        true
    }

    /// Move a live lxapp main into the side panel as an aside, in one commit.
    /// An empty `edge` follows the panel's current edge. The successor main
    /// the core picks becomes active through the plan; its app id (when it is
    /// an lxapp) comes back so the caller can align the lxapp stack.
    fn demote_main_to_aside(&self, surface_id: &str, edge: &str) -> Option<Option<String>> {
        let successor = {
            let mut manager = self.manager.lock().unwrap();
            if manager.graph().role_of(surface_id) != Some(lingxia_surface::Role::Main)
                || manager.graph().is_root_main(surface_id)
            {
                return None;
            }
            let edge = (!edge.trim().is_empty()).then(|| edge_from_name(edge));
            if !manager.demote_main_to_aside(surface_id, edge) {
                return None;
            }
            let graph = manager.graph();
            graph
                .active_main_id
                .as_deref()
                .and_then(|id| graph.get(id))
                .and_then(|surface| match &surface.content {
                    lingxia_surface::SurfaceContent::Lxapp { app_id, .. } => Some(app_id.clone()),
                    _ => None,
                })
        };
        *self.active_main_publication_blocked.lock().unwrap() = false;
        self.commit();
        Some(successor)
    }

    fn replace_host_mains(
        &self,
        registrations: Vec<HostMainSurfaceRegistration>,
    ) -> Result<lingxia_surface::SurfaceSwitcherSnapshot, lingxia_error::Error> {
        let mains = registrations
            .into_iter()
            .map(HostMainSurfaceRegistration::into_surface)
            .collect::<Result<Vec<_>, lingxia_error::Error>>()?;
        {
            let mut declarations = self.native_declarations.lock().unwrap();
            for (surface, presentation) in &mains {
                if let Some((_, None)) = surface.content.native_identity() {
                    declarations.insert(
                        surface.id.clone(),
                        NativeSurfaceDeclaration {
                            surface: surface.clone(),
                            presentation: presentation.clone(),
                            declared_edge: None,
                        },
                    );
                }
            }
        }
        // The commit below makes the host open the active main, without naming a page.
        *self.declared_starts.lock().unwrap() = mains
            .iter()
            .filter_map(|(surface, _)| declared_start(&surface.content))
            .collect();
        let snapshot = self
            .manager
            .lock()
            .unwrap()
            .replace_mains(mains)
            .map_err(|error| lingxia_error::Error::invalid_arg(error.to_string()))?;
        self.commit();
        Ok(snapshot)
    }

    fn open_host_main(
        &self,
        registration: HostMainSurfaceRegistration,
    ) -> Result<lingxia_surface::SurfaceSwitcherSnapshot, lingxia_error::Error> {
        let (surface, presentation) = registration.into_surface()?;
        (self.declared_starts.lock().unwrap()).extend(declared_start(&surface.content));
        if let Some((_, None)) = surface.content.native_identity() {
            self.native_declarations.lock().unwrap().insert(
                surface.id.clone(),
                NativeSurfaceDeclaration {
                    surface: surface.clone(),
                    presentation: presentation.clone(),
                    declared_edge: None,
                },
            );
        }
        let snapshot = self
            .manager
            .lock()
            .unwrap()
            .open_main(surface, presentation)
            .map_err(|error| lingxia_error::Error::invalid_arg(error.to_string()))?;
        self.commit();
        Ok(snapshot)
    }

    /// Add a main without selecting it. Never the first main: the root is the host's
    /// declaration, and a root cannot close. `false` when there is no root yet.
    fn add_main(
        &self,
        surface: lingxia_surface::Surface,
        presentation: lingxia_surface::SurfacePresentation,
    ) -> Result<bool, lingxia_error::Error> {
        {
            let mut manager = self.manager.lock().unwrap();
            if manager.graph().mains().is_empty() {
                return Ok(false);
            }
            manager
                .add_main(surface, presentation)
                .map_err(|error| lingxia_error::Error::invalid_arg(error.to_string()))?;
        }
        self.commit();
        Ok(true)
    }

    fn set_active_main_surface(&self, surface_id: &str) -> bool {
        let active = self.manager.lock().unwrap().set_active_main(surface_id);
        if active {
            *self.active_main_publication_blocked.lock().unwrap() = false;
            self.commit();
        }
        active
    }

    fn switcher_snapshot(&self) -> lingxia_surface::SurfaceSwitcherSnapshot {
        apply_registry_switcher_titles(self.manager.lock().unwrap().switcher_snapshot())
    }

    fn main_surface_content(&self, surface_id: &str) -> Option<lingxia_surface::SurfaceContent> {
        self.manager
            .lock()
            .unwrap()
            .graph()
            .get(surface_id)
            .filter(|surface| surface.role == lingxia_surface::Role::Main)
            .map(|surface| surface.content.clone())
    }

    fn surface_menu(
        &self,
        surface_id: &str,
        parts: lingxia_shell::SurfaceMenuParts,
        rows: &[lingxia_shell::MainRow],
    ) -> Option<lingxia_shell::SurfaceMenuSnapshot> {
        let (snapshot, size_class) = {
            let manager = self.manager.lock().unwrap();
            (manager.switcher_snapshot(), manager.size_class())
        };
        let index = snapshot
            .items
            .iter()
            .position(|item| item.surface_id == surface_id)?;
        let item = &snapshot.items[index];
        Some(lingxia_shell::compose_surface_menu_parts(
            lingxia_shell::SurfaceMenuContext {
                revision: snapshot.revision,
                surface_id: item.surface_id.clone(),
                closable: item.closable,
                movable_to_aside: size_class == lingxia_surface::SizeClass::Regular,
                renameable: item.renameable,
                title_overridden: item.title_overridden,
                has_other_closable: snapshot
                    .items
                    .iter()
                    .any(|candidate| candidate.surface_id != surface_id && candidate.closable),
                has_closable_before: snapshot
                    .items
                    .iter()
                    .take(index)
                    .any(|candidate| candidate.closable),
                has_closable_after: snapshot
                    .items
                    .iter()
                    .skip(index + 1)
                    .any(|candidate| candidate.closable),
            }
            .with_rows(rows),
            parts,
        ))
    }

    fn perform_surface_menu_intent(
        &self,
        intent: lingxia_shell::SurfaceMenuIntent,
    ) -> HostSurfaceMenuExecution {
        let before = self.manager.lock().unwrap().graph().active_main_id.clone();
        let execution = self.perform_surface_menu_intent_deferred(intent);
        if execution.accepted {
            let active_changed = self.manager.lock().unwrap().graph().active_main_id != before;
            if active_changed {
                *self.active_main_publication_blocked.lock().unwrap() = false;
            }
            self.commit();
        }
        execution
    }

    fn perform_surface_menu_intent_deferred(
        &self,
        intent: lingxia_shell::SurfaceMenuIntent,
    ) -> HostSurfaceMenuExecution {
        let (execution, active_changed) = {
            let mut manager = self.manager.lock().unwrap();
            let before = manager.graph().active_main_id.clone();
            let execution = execute_surface_menu_intent(&mut manager, intent);
            let changed = manager.graph().active_main_id != before;
            (execution, changed)
        };
        if active_changed {
            *self.active_main_publication_blocked.lock().unwrap() = true;
        }
        if execution.accepted {
            for surface_id in &execution.removed_surface_ids {
                notify_surface_close_observer(surface_id, "user");
            }
        }
        execution
    }

    fn update_surface_automatic_title(&self, surface_id: &str, title: Option<&str>) -> bool {
        let updated = self
            .manager
            .lock()
            .unwrap()
            .update_automatic_title(surface_id, title);
        if updated {
            self.commit();
        }
        updated
    }

    fn rename_surface(&self, surface_id: &str, title: Option<&str>) -> bool {
        let updated = self.manager.lock().unwrap().rename(surface_id, title);
        if updated {
            self.commit();
        }
        updated
    }

    fn unregister_host_aside(&self, surface_id: &str) {
        let _ = self.close(surface_id, "programmatic");
    }

    /// Mirror a visibility change initiated by the platform shell without
    /// re-entering the platform presenter.
    fn mark_surface_hidden_from_shell(&self, surface_id: &str) -> bool {
        let hidden = self.manager.lock().unwrap().hide(surface_id);
        if hidden {
            self.commit();
            if let Some(observer) = SURFACE_VISIBILITY_OBSERVER.get() {
                let _ = observer(surface_id, false);
            }
        }
        hidden
    }

    /// Focus a surface (any role) and commit. Drives aside-slot tab switches:
    /// the plan's `activeChild` follows the graph focus, so the skin reconciler
    /// swaps the slot's visible child. A float comes to lie over the others.
    /// Returns `false` for an unknown id.
    fn focus_surface(&self, surface_id: &str) -> bool {
        let (known, changed) = {
            let mut manager = self.manager.lock().unwrap();
            match manager.graph().role_of(surface_id) {
                Some(lingxia_surface::Role::Float) => (true, manager.raise_float(surface_id)),
                _ => {
                    let focused = manager.set_focus(surface_id);
                    (focused, focused)
                }
            }
        };
        if changed {
            self.commit();
        }
        known
    }

    fn slot_collapsed(&self, kind: lingxia_surface::SlotKind) -> bool {
        self.manager.lock().unwrap().graph().slot_collapsed(kind)
    }

    fn set_slot_collapsed(&self, kind: lingxia_surface::SlotKind, collapsed: bool) -> bool {
        // Restoring is "show me this region": it also reveals a slot that is
        // hidden for lack of room, as an overlay.
        let changed = {
            let mut manager = self.manager.lock().unwrap();
            if collapsed {
                manager.set_slot_collapsed(kind, true)
            } else {
                manager.reveal_slot(kind)
            }
        };
        if changed {
            self.commit();
        }
        changed
    }

    /// Collapse an occupied slot, or restore a collapsed one. `None` when the
    /// slot holds nothing; otherwise whether it is now collapsed.
    fn toggle_slot_collapsed(&self, kind: lingxia_surface::SlotKind) -> Option<bool> {
        let collapsed = {
            let mut manager = self.manager.lock().unwrap();
            if !manager.slot_occupied(kind) {
                return None;
            }
            // Only a slot on screen collapses; a collapsed one, or one hidden
            // for lack of room, is revealed like its edge handle does.
            let shown = manager
                .presentation_plan()
                .aside_slots
                .iter()
                .any(|slot| slot.kind == kind && slot.visible);
            if shown {
                manager.set_slot_collapsed(kind, true);
            } else {
                manager.reveal_slot(kind);
            }
            shown
        };
        self.commit();
        Some(collapsed)
    }

    fn slot_maximized(&self, kind: lingxia_surface::SlotKind) -> bool {
        self.manager.lock().unwrap().slot_maximized(kind)
    }

    fn restore_maximized_slot(&self) -> bool {
        let restored = self.manager.lock().unwrap().restore_maximized_slot();
        if restored {
            self.commit();
        }
        restored
    }

    fn set_slot_maximized(&self, kind: lingxia_surface::SlotKind, maximized: bool) -> bool {
        let changed = self
            .manager
            .lock()
            .unwrap()
            .set_slot_maximized(kind, maximized);
        if changed {
            self.commit();
        }
        changed
    }

    /// Report the container width so the core resolves size class and physical
    /// aside admission, seeding the root main if absent. Commits whenever the
    /// render plan changes; returns whether the adaptive size class flipped.
    fn set_width(&self, width: f64, root_main: lingxia_surface::Surface) -> bool {
        self.set_layout_metrics(width, None, root_main)
    }

    fn set_layout_metrics(
        &self,
        width: f64,
        sidebar_width: Option<f64>,
        root_main: lingxia_surface::Surface,
    ) -> bool {
        let (class_changed, plan_changed) = {
            let mut manager = self.manager.lock().unwrap();
            let before = manager.presentation_plan();
            let mut seeded = false;
            if manager.graph().mains().is_empty() && !is_registered_owner(&root_main.id) {
                manager.open(root_main);
                seeded = true;
            }
            let class_changed = manager.set_width(width);
            if let Some(sidebar_width) = sidebar_width {
                manager.set_sidebar_width(sidebar_width);
            }
            let after = manager.presentation_plan();
            (class_changed, seeded || before != after)
        };
        if plan_changed {
            self.commit();
        }
        if class_changed {
            // Host docking can change without changing a page's viewport.
            let appids: Vec<String> = get_lxapps_manager()
                .map(|registry| {
                    registry
                        .lxapps
                        .iter()
                        .map(|entry| entry.key().clone())
                        .collect()
                })
                .unwrap_or_default();
            for appid in appids {
                notify_surface_context_observer(&appid);
            }
        }
        class_changed
    }

    fn set_sidebar_width(&self, width: f64) -> bool {
        let plan_changed = {
            let mut manager = self.manager.lock().unwrap();
            let before = manager.presentation_plan();
            manager.set_sidebar_width(width);
            before != manager.presentation_plan()
        };
        if plan_changed {
            self.commit();
        }
        plan_changed
    }

    fn presentation_plan(&self) -> lingxia_surface::LayoutPresentationPlan {
        self.manager.lock().unwrap().presentation_plan()
    }
}

fn lxapp_workspace_presentation(
    content: &lingxia_surface::SurfaceContent,
) -> lingxia_surface::SurfacePresentation {
    let mut presentation = lingxia_surface::SurfacePresentation::for_content(content);
    presentation.capabilities.close = true;
    presentation
}

fn instantiate_native_declaration(
    declaration: NativeSurfaceDeclaration,
    capability: &str,
    instance_key: Option<&str>,
    sequence: Option<u64>,
    requested_role: Option<SurfaceRole>,
    requested_edge: Option<lingxia_surface::Edge>,
) -> (
    lingxia_surface::Surface,
    lingxia_surface::SurfacePresentation,
) {
    let mut surface = declaration.surface;
    let mut presentation = declaration.presentation;
    if surface.role == lingxia_surface::Role::Aside
        && let Some(edge) = declaration.declared_edge.as_deref()
    {
        surface.placement.edge = Some(edge_from_name(edge));
    }
    if let Some(instance_key) = instance_key {
        surface.id = format!(
            "native:{capability}:{}",
            sequence.expect("keyed native instances require a sequence")
        );
        surface.role = requested_role.unwrap_or(surface.role);
        surface.placement = if surface.role == lingxia_surface::Role::Aside {
            lingxia_surface::Placement {
                edge: requested_edge.or(surface.placement.edge),
                preferred_size: surface.placement.preferred_size,
            }
        } else {
            Default::default()
        };
        surface.float = None;
        presentation.capabilities.close = true;
        presentation.capabilities.rename = true;
        presentation.automatic_title = Some(match capability {
            "terminal" => "Terminal".to_string(),
            "browser" => "Browser".to_string(),
            _ => capability.to_string(),
        });
        surface.content = lingxia_surface::SurfaceContent::Native {
            capability: capability.to_string(),
            instance_key: Some(instance_key.to_string()),
        };
    } else {
        surface.content = lingxia_surface::SurfaceContent::Native {
            capability: capability.to_string(),
            instance_key: None,
        };
    }
    (surface, presentation)
}

/// A dock edge from its name; `start` and the default `end` follow the display
/// language's direction.
fn edge_from_name(edge: &str) -> lingxia_surface::Edge {
    use lingxia_surface::Edge;
    match edge {
        "left" => Edge::Left,
        "right" => Edge::Right,
        "start" if display_right_to_left() => Edge::Right,
        "start" => Edge::Left,
        "top" => Edge::Top,
        "bottom" => Edge::Bottom,
        _ => inline_end_edge(),
    }
}

/// Where an aside docks by default: after the main in the display language's direction.
fn inline_end_edge() -> lingxia_surface::Edge {
    if display_right_to_left() {
        lingxia_surface::Edge::Left
    } else {
        lingxia_surface::Edge::Right
    }
}

fn host_aside_node(
    surface_id: &str,
    content: lingxia_surface::SurfaceContent,
    edge: &str,
) -> lingxia_surface::Surface {
    use lingxia_surface::{Placement, Role, Surface, SurfaceOwner, SurfaceState};
    let edge = edge_from_name(edge);
    Surface {
        id: surface_id.to_string(),
        role: Role::Aside,
        content,
        owner: SurfaceOwner::Host,
        placement: Placement {
            edge: Some(edge),
            preferred_size: None,
        },
        state: SurfaceState::Mounted,
        float: None,
    }
}

pub fn register_surface_close_observer(observer: fn(&str, &str) -> bool) {
    let _ = SURFACE_CLOSE_OBSERVER.set(observer);
}

pub fn register_surface_active_main_observer(observer: fn(Option<&str>, Option<&str>) -> bool) {
    let _ = SURFACE_ACTIVE_MAIN_OBSERVER.set(observer);
}

pub fn register_surface_visibility_observer(observer: fn(&str, bool) -> bool) {
    let _ = SURFACE_VISIBILITY_OBSERVER.set(observer);
}

pub(super) fn notify_surface_close_observer(id: &str, reason: &str) {
    if let Some(observer) = SURFACE_CLOSE_OBSERVER.get() {
        let _ = observer(id, reason);
    }
}

pub fn register_surface_context_observer(observer: fn(&str)) {
    let _ = SURFACE_CONTEXT_OBSERVER.set(observer);
}

pub fn register_surface_context_snapshot(snapshot: fn(&str) -> Option<String>) {
    let _ = SURFACE_CONTEXT_SNAPSHOT.set(snapshot);
}

/// Orders pushes to Views. A push built earlier can run later — the initial
/// one is queued to the main thread while a change pushes at once — so each
/// carries a revision and a View keeps the newest it has seen.
static VIEW_CONTEXT_REVISION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The next push's revision. Take it *before* reading the context it will
/// carry: a newer value under an older revision is dropped for good, while an
/// older value under a newer one is only a moment stale.
pub fn next_surface_context_revision() -> u64 {
    VIEW_CONTEXT_REVISION.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1
}

/// The script that hands a page's View this lxapp's adaptive context, read by
/// `useEnv()`. `None` before the Logic runtime can describe it.
#[cfg(test)]
fn view_surface_context_script(appid: &str) -> Option<String> {
    let (payload, revision) = view_surface_context_snapshot(appid)?;
    Some(view_surface_context_script_for(&payload, revision))
}

pub(crate) fn view_surface_context_snapshot(appid: &str) -> Option<(String, u64)> {
    let revision = next_surface_context_revision();
    let payload = SURFACE_CONTEXT_SNAPSHOT.get()?(appid)?;
    Some((payload, revision))
}

/// The same script for context JSON already built under `revision`.
pub(crate) fn view_surface_context_script_for(payload: &str, revision: u64) -> String {
    format!("var f = window.__lingxiaApplySurfaceContext; if (f) f({payload}, {revision});")
}

/// A bridge-config script seeding a new document with the context, so the
/// View has a value from its first frame. Runs before the bridge runtime.
pub(crate) fn view_surface_context_seed(appid: &str) -> Option<String> {
    let revision = next_surface_context_revision();
    let payload = SURFACE_CONTEXT_SNAPSHOT.get()?(appid)?;
    Some(format!(
        "<script>(function(){{var c=window.__LX_BRIDGE_CFG||{{}};window.__LX_BRIDGE_CFG=Object.assign({{}},c,{{surfaceContext:{payload},surfaceContextRevision:{revision}}});}})();</script>"
    ))
}

fn notify_surface_context_observer(window_id: &str) {
    if let Some(observer) = SURFACE_CONTEXT_OBSERVER.get() {
        observer(window_id);
    }
}

#[derive(Debug, Clone)]
pub struct PageSurfaceRequest {
    pub id: String,
    pub target: PageSurfaceTarget,
    pub query: Option<PageQueryInput>,
    pub kind: SurfaceKind,
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub width_ratio: Option<f64>,
    pub height_ratio: Option<f64>,
    pub position: SurfacePosition,
    /// Authoritative core role for this surface. `Aside` is the one path that
    /// docks (splits the main); `Float` is a popup; `Main` is a window. `kind`
    /// still drives the dispose-TTL distinction.
    pub role: lingxia_surface::Role,
    /// Overrides the interaction preset selected by the opening API.
    pub interaction: Option<lingxia_surface::SurfaceInteraction>,
}

impl PageSurfaceRequest {
    /// Required identity and content. Optional fields start unset; a float
    /// overlay is the honest default for a sheet that did not pick a shape.
    /// There is no `Default` — an empty id is not a request.
    pub fn new(id: impl Into<String>, target: PageSurfaceTarget) -> Self {
        Self {
            id: id.into(),
            target,
            query: None,
            kind: SurfaceKind::Overlay,
            width: None,
            height: None,
            width_ratio: None,
            height_ratio: None,
            position: SurfacePosition::Center,
            role: lingxia_surface::Role::Float,
            interaction: None,
        }
    }

    /// A bottom sheet over everything, `height_ratio` of the window high, with a close button.
    pub(crate) fn sheet(self, height_ratio: f64) -> Self {
        self.kind(SurfaceKind::Overlay)
            .role(lingxia_surface::Role::Float)
            .width_ratio(1.0)
            .height_ratio(height_ratio.clamp(0.1, 1.0))
            .position(SurfacePosition::Bottom)
            .interaction(lingxia_surface::SurfaceInteraction {
                close_button: true,
                dismiss: lingxia_surface::FloatDismiss::Manual,
                modal: true,
            })
    }

    /// A full-height panel on the window's left edge, `width` points wide; a tap outside closes it.
    pub(crate) fn drawer(self, width: f64) -> Self {
        self.kind(SurfaceKind::Overlay)
            .role(lingxia_surface::Role::Float)
            .width_ratio(None)
            .width(width.max(1.0))
            .height_ratio(1.0)
            .position(SurfacePosition::Left)
            .interaction(lingxia_surface::SurfaceInteraction {
                close_button: false,
                dismiss: lingxia_surface::FloatDismiss::TapOutside,
                modal: true,
            })
    }

    /// A dialog in the middle of the window, sized in points, with a close button.
    #[cfg(feature = "webview")]
    pub(crate) fn dialog(self, width: f64, height: f64) -> Self {
        self.kind(SurfaceKind::Overlay)
            .role(lingxia_surface::Role::Float)
            .width(width.max(1.0))
            .height(height.max(1.0))
            .position(SurfacePosition::Center)
            .interaction(lingxia_surface::SurfaceInteraction {
                close_button: true,
                dismiss: lingxia_surface::FloatDismiss::Manual,
                modal: true,
            })
    }

    pub fn query(mut self, query: impl Into<Option<PageQueryInput>>) -> Self {
        self.query = query.into();
        self
    }

    pub fn kind(mut self, kind: SurfaceKind) -> Self {
        self.kind = kind;
        self
    }

    pub fn width(mut self, width: impl Into<Option<f64>>) -> Self {
        self.width = width.into();
        self
    }

    pub fn height(mut self, height: impl Into<Option<f64>>) -> Self {
        self.height = height.into();
        self
    }

    pub fn width_ratio(mut self, width_ratio: impl Into<Option<f64>>) -> Self {
        self.width_ratio = width_ratio.into();
        self
    }

    pub fn height_ratio(mut self, height_ratio: impl Into<Option<f64>>) -> Self {
        self.height_ratio = height_ratio.into();
        self
    }

    pub fn position(mut self, position: SurfacePosition) -> Self {
        self.position = position;
        self
    }

    pub fn role(mut self, role: lingxia_surface::Role) -> Self {
        self.role = role;
        self
    }

    pub fn interaction(
        mut self,
        interaction: impl Into<Option<lingxia_surface::SurfaceInteraction>>,
    ) -> Self {
        self.interaction = interaction.into();
        self
    }

    /// Centred over the whole window, as a cover: nothing is left for its page to lie over.
    fn covers_window(&self) -> bool {
        let whole = |ratio: Option<f64>| ratio.is_some_and(|ratio| ratio >= 1.0);
        self.position == SurfacePosition::Center
            && whole(self.width_ratio)
            && whole(self.height_ratio)
    }
}

#[derive(Debug, Clone)]
pub enum PageSurfaceTarget {
    Page(PageTarget),
    Url(String),
}

#[derive(Debug, Clone)]
pub struct PageSurface {
    pub id: String,
    pub page_path: Option<String>,
    pub page_instance_id: Option<String>,
    pub kind: SurfaceKind,
    pub role: lingxia_surface::Role,
    pub position: SurfacePosition,
    pub presentation: String,
    /// Window decoration this surface was opened with. Drives the page-chrome
    /// top inset so a `chrome: 'full'` page can lay out under the drag strip.
    pub chrome: WindowChrome,
}

/// Resolved identity and declaration-owned role of a managed native surface.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManagedNativeSurface {
    pub surface_id: String,
    pub role: lingxia_surface::Role,
}

/// See [`LxApp::shell_surface_identity`].
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShellSurfaceIdentity {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub declaration: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
}

/// The graph id of main browser tab `tab_id`'s surface.
pub fn browser_main_surface_id(tab_id: &str) -> String {
    format!("{BROWSER_MAIN_SURFACE_PREFIX}{tab_id}")
}

/// The tab behind main browser surface `surface_id`; `None` for any other surface.
pub fn browser_main_tab_id(surface_id: &str) -> Option<&str> {
    surface_id.strip_prefix(BROWSER_MAIN_SURFACE_PREFIX)
}

const BROWSER_MAIN_SURFACE_PREFIX: &str = "browser-tab:";

/// The main browser tab `tab_id`, as a window main.
fn browser_main_surface(tab_id: &str, initial_url: &str) -> lingxia_surface::Surface {
    lingxia_surface::Surface::browser(
        browser_main_surface_id(tab_id),
        lingxia_surface::Role::Main,
        initial_url,
    )
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HostMainSurfaceRegistration {
    pub id: String,
    pub content: lingxia_surface::SurfaceContent,
    pub presentation: lingxia_surface::SurfacePresentation,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HostSurfaceMenuExecution {
    pub accepted: bool,
    pub removed_surface_ids: Vec<String>,
    pub snapshot: lingxia_surface::SurfaceSwitcherSnapshot,
}

impl HostSurfaceMenuExecution {
    fn rejected(snapshot: lingxia_surface::SurfaceSwitcherSnapshot) -> Self {
        Self {
            accepted: false,
            removed_surface_ids: Vec::new(),
            snapshot,
        }
    }
}

fn execute_surface_menu_intent(
    manager: &mut lingxia_surface::SurfaceManager,
    intent: lingxia_shell::SurfaceMenuIntent,
) -> HostSurfaceMenuExecution {
    let before = manager.switcher_snapshot();
    let Some(item) = before
        .items
        .iter()
        .find(|item| item.surface_id == intent.surface_id)
    else {
        return HostSurfaceMenuExecution::rejected(before);
    };
    if before.revision != intent.revision {
        return HostSurfaceMenuExecution::rejected(before);
    }

    let mut removed_surface_ids = Vec::new();
    let accepted = match intent.action {
        lingxia_shell::SurfaceMenuAction::Switcher { action } => match action {
            lingxia_shell::SurfaceMenuBuiltinAction::MoveToAside => {
                item.closable
                    && manager.demote_main_to_aside(&intent.surface_id, Some(inline_end_edge()))
            }
            lingxia_shell::SurfaceMenuBuiltinAction::Rename => intent
                .value
                .as_deref()
                .map(str::trim)
                .filter(|title| !title.is_empty())
                .is_some_and(|title| manager.rename(&intent.surface_id, Some(title))),
            lingxia_shell::SurfaceMenuBuiltinAction::ResetTitle => {
                item.renameable && manager.rename(&intent.surface_id, None)
            }
            lingxia_shell::SurfaceMenuBuiltinAction::Close
            | lingxia_shell::SurfaceMenuBuiltinAction::CloseApp => {
                if !item.closable {
                    false
                } else {
                    match manager.close(&intent.surface_id) {
                        lingxia_surface::CloseOutcome::Closed { removed } => {
                            removed_surface_ids = removed;
                            true
                        }
                        lingxia_surface::CloseOutcome::RejectedRoot { .. }
                        | lingxia_surface::CloseOutcome::NotFound => false,
                    }
                }
            }
            lingxia_shell::SurfaceMenuBuiltinAction::CloseOthers => {
                removed_surface_ids = manager.close_other_mains(&intent.surface_id);
                !removed_surface_ids.is_empty()
            }
            lingxia_shell::SurfaceMenuBuiltinAction::CloseAfter => {
                removed_surface_ids = manager.close_mains_after(&intent.surface_id);
                !removed_surface_ids.is_empty()
            }
        },
        // Provider actions are dispatched by the provider integration, never
        // interpreted as shell lifecycle operations. Browser tabs are not
        // graph surfaces: the platform runs their actions.
        lingxia_shell::SurfaceMenuAction::Information {}
        | lingxia_shell::SurfaceMenuAction::Lxapp { .. }
        | lingxia_shell::SurfaceMenuAction::Browser { .. }
        | lingxia_shell::SurfaceMenuAction::External { .. } => false,
    };
    HostSurfaceMenuExecution {
        accepted,
        removed_surface_ids,
        snapshot: manager.switcher_snapshot(),
    }
}

/// The lxapp a declared main shows, and the page it is declared to start at.
fn declared_start(content: &lingxia_surface::SurfaceContent) -> Option<(String, String)> {
    match content {
        lingxia_surface::SurfaceContent::Lxapp {
            app_id,
            path: Some(path),
        } if !path.is_empty() => Some((app_id.clone(), path.clone())),
        _ => None,
    }
}

impl HostMainSurfaceRegistration {
    fn into_surface(
        self,
    ) -> Result<
        (
            lingxia_surface::Surface,
            lingxia_surface::SurfacePresentation,
        ),
        lingxia_error::Error,
    > {
        if let Some(appid) = self.content.app_id() {
            refuse_registered_owner(appid)?;
        }
        let id = self.id.trim().to_string();
        if id.is_empty() {
            return Err(lingxia_error::Error::invalid_arg(
                "host main surface id must not be empty",
            ));
        }
        Ok((
            lingxia_surface::Surface {
                id,
                role: lingxia_surface::Role::Main,
                content: self.content,
                owner: lingxia_surface::SurfaceOwner::Host,
                placement: Default::default(),
                state: lingxia_surface::SurfaceState::Mounted,
                float: None,
            },
            self.presentation,
        ))
    }
}

/// Automation-facing metadata for a live lxapp-owned surface.
#[derive(Debug, Clone, serde::Serialize)]
pub struct LxAppRuntimeSurfaceInfo {
    pub appid: String,
    pub id: String,
    pub content: &'static str,
    pub target: String,
    pub owner_page_instance_id: Option<String>,
    pub content_page_instance_id: Option<String>,
    pub kind: &'static str,
    pub role: &'static str,
    pub url_callback: bool,
    pub ephemeral_web_data: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct SurfaceRecord {
    /// Window decoration, so the page-chrome layout can publish the drag
    /// strip's height to the page hosted inside.
    pub chrome: WindowChrome,
    pub owner_page_instance_id: Option<String>,
    /// The page instance hosted inside this surface (when content is a page).
    /// Used to close the surface when its inner page is disposed (e.g. SDK
    /// reclaim after long hide) so the owner's `Surface` handle reliably
    /// receives an onClose event.
    pub content_page_instance_id: Option<String>,
    pub content: SurfaceContentKind,
    pub target: String,
    pub kind: SurfaceKind,
    /// As it opened; the window's graph has the role it holds now.
    pub role: lingxia_surface::Role,
    pub covers_window: bool,
    pub url_callback: bool,
    pub ephemeral_web_data: bool,
    /// Answers for a URL surface's navigations until the record goes.
    #[cfg(feature = "webview")]
    pub document: Option<std::sync::Arc<crate::web_navigation::OpenUrlSurface>>,
}

/// What a URL surface shows its web content for.
#[derive(Default)]
struct WebContent {
    ephemeral: bool,
    /// Native code waits for a callback URL in it.
    #[cfg(feature = "webview")]
    callback: Option<crate::web_navigation::CallbackWait>,
    /// A live browser tab moved in, shown as it is.
    browser_tab_id: Option<String>,
}

impl WebContent {
    fn waits_for_callback(&self) -> bool {
        #[cfg(feature = "webview")]
        return self.callback.is_some();
        #[cfg(not(feature = "webview"))]
        false
    }
}

impl SurfaceRecord {
    /// A float over the host's whole window covers its title bar; a phone's screen has none.
    pub(crate) fn keeps_drag_strip(&self, host: host_class::HostClass) -> bool {
        self.chrome == WindowChrome::Full
            && (self.kind == SurfaceKind::Window || host == host_class::HostClass::Desktop)
    }
}

impl LxApp {
    pub fn open_surface(
        &self,
        request: PageSurfaceRequest,
    ) -> Result<PageSurface, lingxia_error::Error> {
        self.open_surface_with_chrome(request, WindowChrome::default())
    }

    /// Opens a surface with explicit window decoration.
    ///
    /// Decoration stays outside [`PageSurfaceRequest`] so provider crates that
    /// construct that public request remain source-compatible.
    pub fn open_surface_with_chrome(
        &self,
        request: PageSurfaceRequest,
        chrome: WindowChrome,
    ) -> Result<PageSurface, lingxia_error::Error> {
        // On a float `Full` is the runtime's own: it covers the host's window.
        let chrome = match request.kind {
            SurfaceKind::Window => chrome,
            SurfaceKind::Overlay => WindowChrome::default(),
        };
        self.open_surface_with_web_content(
            request,
            chrome,
            WebContent::default(),
            self.owner_in_front(),
        )
    }

    /// Show a live main-area browser tab in the side panel, at the panel's
    /// current edge. The caller has already handed the tab to `self`
    /// (`lingxia_browser::demote_tab_to_standalone`); the surface takes it
    /// over as it is, never merging into an open tab of the same URL.
    pub fn open_browser_tab_aside(
        &self,
        tab_id: &str,
        url: &str,
    ) -> Result<PageSurface, lingxia_error::Error> {
        let tab_id = tab_id.trim();
        if tab_id.is_empty() {
            return Err(lingxia_error::Error::invalid_arg(
                "browser tab id must not be empty",
            ));
        }
        let edge = self.side_panel_dock_edge();
        let mut request = PageSurfaceRequest::new(
            format!("browser-tab:{tab_id}"),
            PageSurfaceTarget::Url(url.to_string()),
        );
        request.role = lingxia_surface::Role::Aside;
        request.position = match edge {
            lingxia_surface::Edge::Left => SurfacePosition::Left,
            lingxia_surface::Edge::Top => SurfacePosition::Top,
            lingxia_surface::Edge::Bottom => SurfacePosition::Bottom,
            lingxia_surface::Edge::Right => SurfacePosition::Right,
        };
        let web = WebContent {
            browser_tab_id: Some(tab_id.to_string()),
            ..WebContent::default()
        };
        self.open_surface_with_web_content(
            request,
            WindowChrome::default(),
            web,
            self.owner_in_front(),
        )
    }

    /// How wide a drawer that asks for `width` is here.
    pub(crate) fn drawer_width(&self, width: f64) -> f64 {
        if host_class::host_class() == host_class::HostClass::Desktop {
            return width;
        }
        let controller = window_controller(PRIMARY_WINDOW, &self.platform);
        let window = controller.manager.lock().unwrap().width();
        touch_drawer_width(width, window, self.platform.screen_info())
    }

    /// Opens a page of this lxapp as the host's own surface, with an isolated page instance: it
    /// outlives the page in front and stays whichever lxapp is. Native-initiated pages use it.
    pub(crate) fn open_host_page_surface(
        &self,
        request: PageSurfaceRequest,
        chrome: WindowChrome,
    ) -> Result<PageSurface, lingxia_error::Error> {
        self.open_surface_with_web_content(
            request,
            chrome,
            WebContent::default(),
            lingxia_surface::SurfaceOwner::Host,
        )
    }

    /// What an lxapp opens is its caller's: the page in front, else the lxapp.
    fn owner_in_front(&self) -> lingxia_surface::SurfaceOwner {
        let app_id = self.appid.clone();
        match self.current_page() {
            Ok(page) => lingxia_surface::SurfaceOwner::Page {
                app_id,
                page_instance_id: page.instance_id().to_string(),
            },
            Err(_) => lingxia_surface::SurfaceOwner::Lxapp { app_id },
        }
    }

    /// `owner` is whose the surface is: it closes with a page, and on a desktop shows with an lxapp.
    fn open_surface_with_web_content(
        &self,
        request: PageSurfaceRequest,
        chrome: WindowChrome,
        web: WebContent,
        owner: lingxia_surface::SurfaceOwner,
    ) -> Result<PageSurface, lingxia_error::Error> {
        let url_callback = web.waits_for_callback();
        if !self.may_show() {
            return Err(
                lingxia_error::Error::invalid_state("this lxapp is not open")
                    .with_reason("appClosed"),
            );
        }

        let id = request.id.trim().to_string();
        if id.is_empty() {
            return Err(lingxia_error::Error::invalid_arg(
                "surface id must not be empty",
            ));
        }

        let interaction = request.interaction.unwrap_or_else(|| {
            if url_callback {
                lingxia_surface::SurfaceInteraction::url_callback()
            } else if request.kind == SurfaceKind::Window {
                lingxia_surface::SurfaceInteraction::window()
            } else {
                lingxia_surface::SurfaceInteraction::standard()
            }
        });
        validate_surface_interaction(request.kind, url_callback, interaction)?;

        // A window-kind surface is a bare standalone window (no sidebar / shell
        // chrome). It is NOT part of the main window's adaptive layout, so it
        // must bypass the per-window surface graph / reconciler entirely.
        if request.kind == SurfaceKind::Window {
            refuse_registered_owner(&self.appid)?;
            return self.open_window_surface(id, request, interaction, chrome);
        }

        let owner_pid = match &owner {
            lingxia_surface::SurfaceOwner::Page {
                page_instance_id, ..
            } => Some(page_instance_id.clone()),
            _ => None,
        };
        let covers_window = request.covers_window();
        let presentation_kind = match request.kind {
            SurfaceKind::Window => PresentationKind::Window,
            SurfaceKind::Overlay => PresentationKind::Overlay,
        };
        let (path, page_instance_id, content, page_path) = match request.target {
            PageSurfaceTarget::Page(target) => {
                let page_owner = owner_pid
                    .clone()
                    .and_then(PageInstanceId::parse)
                    .map(PageOwner::Page)
                    .unwrap_or_else(|| PageOwner::Scene(SceneId("system".to_string())));
                let isolated = !matches!(owner, lingxia_surface::SurfaceOwner::Lxapp { .. });
                let created = self.create_page_instance_with_isolation(
                    page_owner,
                    target,
                    request.query,
                    presentation_kind,
                    isolated,
                )?;
                (
                    created.resolved_path.clone(),
                    created.page_instance_id.to_string(),
                    SurfaceContentKind::Page,
                    Some(created.resolved_path),
                )
            }
            #[cfg(feature = "webview")]
            PageSurfaceTarget::Url(url) => (url, String::new(), SurfaceContentKind::Url, None),
            #[cfg(not(feature = "webview"))]
            PageSurfaceTarget::Url(_) => return Err(crate::webview_unsupported("a URL surface")),
        };

        let content_page_instance_id = if page_instance_id.is_empty() {
            None
        } else {
            Some(page_instance_id.clone())
        };
        let controller = window_controller(PRIMARY_WINDOW, &self.platform);
        // Default to the requested kind/position; the core may arbitrate a
        // different role (e.g. an aside downgraded to a main on a compact
        // window), in which case the native presentation must follow the
        // arbitrated outcome — the core graph is the single source of truth.
        let mut present_kind = request.kind;
        let mut present_position = request.position;
        let mut present_role = lingxia_surface::Role::Main;
        let mut resolved_id = id.clone();
        let mut reused = false;
        let mut overlay = false;
        // Surfaces the core evicted to make room for this one (arbitration
        // replacement). Closed natively after the new surface is presented so
        // the platform never leaks the victim's window/pane.
        let mut evicted: Vec<String> = Vec::new();
        let opening = controller.opening();
        if self.state.lock().is_ok() {
            // Mirror into the Adaptive Surface Layout core (authoritative model).
            let node = self.build_surface_node(
                &id,
                content,
                request.position,
                &path,
                &page_path,
                owner,
                request.role,
                !url_callback && web.browser_tab_id.is_none(),
                interaction,
            );
            let opened = controller.open_node(node, request.position);
            present_kind = opened.kind;
            present_position = opened.position;
            present_role = opened.role;
            resolved_id = opened.surface_id;
            evicted = opened.evicted;
            reused = opened.reused;
            overlay = opened.overlay;
        }

        if reused {
            if !page_instance_id.is_empty() {
                let _ = dispose_page_instance_by_id(&page_instance_id, CloseReason::Programmatic);
            }
            drop(opening);
            controller.commit();
            return Ok(PageSurface {
                id: resolved_id,
                page_path: None,
                page_instance_id: None,
                kind: present_kind,
                role: present_role,
                position: present_position,
                presentation: surface_presentation(present_kind, present_role, overlay).to_string(),
                chrome,
            });
        }

        if let Ok(state) = self.state.lock() {
            state.surfaces.lock().unwrap().insert(
                id.clone(),
                SurfaceRecord {
                    chrome,
                    owner_page_instance_id: owner_pid.clone(),
                    content_page_instance_id,
                    content,
                    target: path.clone(),
                    kind: present_kind,
                    role: present_role,
                    covers_window,
                    url_callback,
                    ephemeral_web_data: web.ephemeral,
                    #[cfg(feature = "webview")]
                    document: (content == SurfaceContentKind::Url).then(|| {
                        let callback = web.callback;
                        std::sync::Arc::new(crate::web_navigation::OpenUrlSurface::new(
                            &id,
                            std::sync::Arc::downgrade(&self.clone_arc()),
                            callback,
                        ))
                    }),
                },
            );
        }
        self.push_surface_floats(&id);

        self.republish_full_chrome(chrome, &page_instance_id);

        let present_result = self
            .platform_surface_content(content, &path, &page_instance_id)
            .and_then(|content| {
                self.platform.present_surface(PlatformSurfaceRequest {
                    id: id.clone(),
                    app_id: self.appid.clone(),
                    owner_session_id: self.session_id(),
                    content,
                    kind: present_kind,
                    width: finite_or_nan(request.width),
                    height: finite_or_nan(request.height),
                    width_ratio: finite_or_nan(request.width_ratio),
                    height_ratio: finite_or_nan(request.height_ratio),
                    position: present_position,
                    role: present_role.into(),
                    interaction,
                    chrome,
                    ephemeral_web_data: web.ephemeral,
                    url_callback,
                    browser_tab_id: web.browser_tab_id,
                })
            });
        if let Err(err) = present_result {
            self.forget_surface(&id);
            if !page_instance_id.is_empty() {
                let _ = dispose_page_instance_by_id(&page_instance_id, CloseReason::Programmatic);
            }
            if url_callback {
                warn!("A web document was not shown: {err}").with_appid(self.appid.clone());
                return Err(lingxia_error::Error::invalid_state(
                    "the system could not show the window over this lxapp",
                )
                .with_reason("appNotShown"));
            }
            return Err(err);
        }
        drop(opening);

        // Now that the replacement is up, close the surfaces the core evicted.
        // The graph is window-global, so a victim may belong to the host or
        // another lxapp; `close_surface` no-ops for those. For a non-local
        // victim fire the global close observer (routes onClose to the owner by
        // id). The commit below is the single visibility projection and drops
        // evicted providers from the rendered tree.
        for victim in &evicted {
            let owned = self
                .state
                .lock()
                .ok()
                .map(|state| state.surfaces.lock().unwrap().contains_key(victim.as_str()))
                .unwrap_or(false);
            if owned {
                let _ = self.close_surface(victim, "programmatic");
            } else {
                notify_surface_close_observer(victim, "programmatic");
            }
        }

        // Reconcile aside docking from the (now-mutated) core graph.
        controller.commit();

        Ok(PageSurface {
            id: resolved_id,
            page_path,
            page_instance_id: (!page_instance_id.is_empty()).then_some(page_instance_id),
            kind: present_kind,
            role: present_role,
            position: present_position,
            presentation: surface_presentation(present_kind, present_role, overlay).to_string(),
            chrome,
        })
    }

    /// The isolated page can finish mounting before its surface record is inserted. Its
    /// mount-time chrome publication then sees no full-chrome owner and publishes a zero
    /// inset. Publish once more after the record becomes authoritative; whichever task runs
    /// last now sees the record.
    fn republish_full_chrome(&self, chrome: WindowChrome, page_instance_id: &str) {
        if chrome == WindowChrome::Full
            && let Some(page) = self.get_page_by_instance_id_str(page_instance_id)
        {
            let revision = self.next_page_chrome_revision();
            let app = self.clone_arc();
            std::mem::drop(crate::executor::spawn(async move {
                if let Err(err) = app.publish_realized_page_chrome(&page, revision).await {
                    warn!("Failed to publish window Page Chrome snapshot: {}", err)
                        .with_appid(app.appid.clone());
                }
            }));
        }
    }

    /// Present a bare standalone window surface. Unlike
    /// `open_surface`, this does NOT mirror into the per-window surface graph or
    /// run the layout reconciler — a standalone window lives outside the main
    /// window's adaptive layout. It still reuses the page-instance creation and
    /// the `SurfaceRecord` bookkeeping so close()/dispose work, and presents
    /// directly with `kind: Window` / `role: Main` so macOS routes it to the
    /// bare-window (kindWindow) path in `LxAppSurface`.
    /// What a shell is asked to show: a page by its instance's webview tag,
    /// a URL as given.
    fn platform_surface_content(
        &self,
        kind: SurfaceContentKind,
        target: &str,
        page_instance_id: &str,
    ) -> Result<SurfaceContent, lingxia_error::Error> {
        match kind {
            SurfaceContentKind::Url => Ok(SurfaceContent::Url {
                url: target.to_string(),
            }),
            SurfaceContentKind::Page => self
                .get_page_by_instance_id_str(page_instance_id)
                .map(|page| SurfaceContent::Page {
                    webtag: page.webtag().key().to_string(),
                })
                // Its View failed at once, which removed it.
                .ok_or_else(|| {
                    lingxia_error::Error::internal(format!(
                        "surface page instance is gone: {page_instance_id}"
                    ))
                }),
        }
    }

    fn open_window_surface(
        &self,
        id: String,
        request: PageSurfaceRequest,
        interaction: lingxia_surface::SurfaceInteraction,
        chrome: WindowChrome,
    ) -> Result<PageSurface, lingxia_error::Error> {
        let owner_page_instance_id = self.current_page().ok().map(|page| page.instance_id());
        let owner = owner_page_instance_id
            .clone()
            .map(PageOwner::Page)
            .unwrap_or_else(|| PageOwner::Scene(SceneId("system".to_string())));
        let (path, page_instance_id, content, page_path) = match request.target {
            PageSurfaceTarget::Page(target) => {
                let created = self.create_page_instance(
                    owner,
                    target,
                    request.query,
                    PresentationKind::Window,
                )?;
                (
                    created.resolved_path.clone(),
                    created.page_instance_id.to_string(),
                    SurfaceContentKind::Page,
                    Some(created.resolved_path),
                )
            }
            PageSurfaceTarget::Url(_) => {
                return Err(lingxia_error::Error::invalid_arg(
                    "a window hosts this lxapp's own page, not external web",
                ));
            }
        };

        let content_page_instance_id = if page_instance_id.is_empty() {
            None
        } else {
            Some(page_instance_id.clone())
        };
        let owner_pid = owner_page_instance_id.map(|id| id.to_string());
        if let Ok(state) = self.state.lock() {
            state.surfaces.lock().unwrap().insert(
                id.clone(),
                SurfaceRecord {
                    chrome,
                    owner_page_instance_id: owner_pid,
                    content_page_instance_id,
                    content,
                    target: path.clone(),
                    kind: SurfaceKind::Window,
                    role: lingxia_surface::Role::Main,
                    covers_window: false,
                    url_callback: false,
                    ephemeral_web_data: false,
                    #[cfg(feature = "webview")]
                    document: None,
                },
            );
        }

        self.republish_full_chrome(chrome, &page_instance_id);
        let controller = window_controller(PRIMARY_WINDOW, &self.platform);
        controller.set_own_window(&id, Some(&self.appid));

        // Present directly with the authoritative window mapping; do NOT consult
        // the graph (no open_node / present_params_for_role).
        let present_result = self
            .platform_surface_content(content, &path, &page_instance_id)
            .and_then(|content| {
                self.platform.present_surface(PlatformSurfaceRequest {
                    id: id.clone(),
                    app_id: self.appid.clone(),
                    owner_session_id: self.session_id(),
                    content,
                    kind: SurfaceKind::Window,
                    width: finite_or_nan(request.width),
                    height: finite_or_nan(request.height),
                    width_ratio: finite_or_nan(request.width_ratio),
                    height_ratio: finite_or_nan(request.height_ratio),
                    position: SurfacePosition::Center,
                    role: PlatformSurfaceRole::Main,
                    interaction,
                    chrome,
                    // Window surfaces host this lxapp's own pages, never external web.
                    ephemeral_web_data: false,
                    url_callback: false,
                    browser_tab_id: None,
                })
            });
        if let Err(err) = present_result {
            // Remove only our bookkeeping; there is no graph node to close.
            controller.set_own_window(&id, None);
            if let Ok(state) = self.state.lock() {
                state.surfaces.lock().unwrap().remove(&id);
            }
            if !page_instance_id.is_empty() {
                let _ = dispose_page_instance_by_id(&page_instance_id, CloseReason::Programmatic);
            }
            return Err(err);
        }

        Ok(PageSurface {
            id,
            page_path,
            page_instance_id: (!page_instance_id.is_empty()).then_some(page_instance_id),
            kind: SurfaceKind::Window,
            role: lingxia_surface::Role::Main,
            position: SurfacePosition::Center,
            presentation: "window".to_string(),
            chrome,
        })
    }

    pub fn close_surface(&self, id: &str, reason: &str) -> Result<(), lingxia_error::Error> {
        let id = id.trim();
        if id.is_empty() {
            return Err(lingxia_error::Error::invalid_arg(
                "surface id must not be empty",
            ));
        }

        let controller = window_controller(PRIMARY_WINDOW, &self.platform);
        let is_known = self
            .state
            .lock()
            .ok()
            .map(|state| state.surfaces.lock().unwrap().contains_key(id))
            .unwrap_or(false)
            || controller.contains(id);
        if !is_known {
            return Ok(());
        }
        if controller.is_root_main(id) {
            return Err(lingxia_error::Error::invalid_state(format!(
                "root main surface '{id}' cannot be closed"
            ))
            .with_reason("rootSurfaceLocked"));
        }

        let platform_owner_appid = surface_owner_appid(id).unwrap_or_else(|| self.appid.clone());
        match self
            .platform
            .close_surface(&platform_owner_appid, id, reason)
        {
            Ok(()) => {
                let mut removed = controller.close(id, reason).into_removed();
                if !removed.iter().any(|removed| removed == id) {
                    removed.push(id.to_string());
                }
                for removed_id in removed {
                    if !self.remove_surface_record(&removed_id, reason) {
                        remove_surface_record_from_owner(&removed_id, reason);
                    }
                }
                Ok(())
            }
            Err(err) => Err(err),
        }
    }

    /// Forgets a surface that closed; `false` when this lxapp does not own it.
    fn remove_surface_record(&self, id: &str, reason: &str) -> bool {
        let removed = self
            .state
            .lock()
            .ok()
            .and_then(|state| state.surfaces.lock().ok()?.remove(id));
        let Some(record) = &removed else {
            return false;
        };
        dispose_surface_content(record, reason);
        self.check_plugin_flow_after_surface_closed(id);
        true
    }

    /// Shows `start_url` in a window of the framework's own until `callback`'s wait ends, with a web
    /// session of its own. It shows and hides with this lxapp, whichever page is in front. A float
    /// of the host's over the window owns it instead: it shows above that and closes with its page.
    /// Answers its surface id.
    #[cfg(feature = "webview")]
    pub(crate) fn open_callback_window(
        &self,
        start_url: String,
        callback: crate::web_navigation::CallbackWait,
        place: impl FnOnce(PageSurfaceRequest) -> PageSurfaceRequest,
    ) -> Result<String, lingxia_error::Error> {
        let mut request = place(PageSurfaceRequest::new(
            format!("web-document:{}", uuid::Uuid::new_v4().simple()),
            PageSurfaceTarget::Url(start_url),
        ));
        // There a drawer may leave nothing beside it to press.
        if host_class::host_class() == host_class::HostClass::Mobile
            && let Some(interaction) = &mut request.interaction
        {
            interaction.close_button = true;
        }
        let web = WebContent {
            ephemeral: true,
            callback: Some(callback),
            browser_tab_id: None,
        };
        let over = window_controller(PRIMARY_WINDOW, &self.platform).host_float_in_front();
        let owner = over.as_deref().and_then(float_page_owner);
        let over = over.filter(|_| owner.is_some());
        let owner = owner.unwrap_or_else(|| lingxia_surface::SurfaceOwner::Lxapp {
            app_id: self.appid.clone(),
        });
        let surface =
            self.open_surface_with_web_content(request, WindowChrome::default(), web, owner)?;
        // The float may have closed before it had this one to close with it.
        if over.is_some_and(|float| surface_owner_appid(&float).is_none()) {
            let _ = self.close_surface(&surface.id, "owner_closed");
        }
        Ok(surface.id)
    }

    /// Whether a surface with this id is currently open on this lxapp. Flips
    /// false once the surface closes for any reason, including the user
    /// dismissing it — poll it to bound a wait on a surface-driven flow.
    pub fn has_surface(&self, id: &str) -> bool {
        self.state
            .lock()
            .ok()
            .map(|state| state.surfaces.lock().unwrap().contains_key(id))
            .unwrap_or(false)
    }

    /// Snapshot all live dynamic surfaces owned by this lxapp.
    pub fn runtime_surface_info(&self) -> Vec<LxAppRuntimeSurfaceInfo> {
        let mut surfaces = self
            .state
            .lock()
            .ok()
            .map(|state| {
                state
                    .surfaces
                    .lock()
                    .map(|surfaces| {
                        surfaces
                            .iter()
                            .map(|(id, record)| runtime_surface_info(&self.appid, id, record))
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default()
            })
            .unwrap_or_default();
        surfaces.sort_by(|left, right| left.id.cmp(&right.id));
        surfaces
    }

    pub fn show_surface(&self, id: &str) -> Result<(), lingxia_error::Error> {
        let id = id.trim();
        if id.is_empty() {
            return Err(lingxia_error::Error::invalid_arg(
                "surface id must not be empty",
            ));
        }
        let platform_owner_appid = surface_owner_appid(id).unwrap_or_else(|| self.appid.clone());
        let controller = window_controller(PRIMARY_WINDOW, &self.platform);
        if controller.contains(id) {
            controller.show_surface(&platform_owner_appid, id)
        } else if self.has_surface(id) {
            self.platform.show_surface(&platform_owner_appid, id)?;
            controller.set_own_window(id, Some(&platform_owner_appid));
            Ok(())
        } else {
            Err(lingxia_error::Error::invalid_arg(format!(
                "unknown surface: {id}"
            )))
        }
    }

    pub fn hide_surface(&self, id: &str) -> Result<(), lingxia_error::Error> {
        let id = id.trim();
        if id.is_empty() {
            return Err(lingxia_error::Error::invalid_arg(
                "surface id must not be empty",
            ));
        }
        let platform_owner_appid = surface_owner_appid(id).unwrap_or_else(|| self.appid.clone());
        let controller = window_controller(PRIMARY_WINDOW, &self.platform);
        if controller.contains(id) {
            controller.hide_surface(&platform_owner_appid, id)
        } else if self.has_surface(id) {
            self.platform.hide_surface(&platform_owner_appid, id)?;
            controller.set_own_window(id, None);
            Ok(())
        } else {
            Err(lingxia_error::Error::invalid_arg(format!(
                "unknown surface: {id}"
            )))
        }
    }

    /// Show or hide a host-declared top-level surface (e.g. the AI-chat panel
    /// or terminal) by its `ui` id. `edge` overrides the declared edge for
    /// this show; `None` keeps the current placement. Delegates to the
    /// platform host shell; platforms without one return an error.
    pub async fn set_shell_surface_visible(
        &self,
        id: &str,
        visible: bool,
        role: Option<SurfaceRole>,
        edge: Option<&str>,
    ) -> Result<(), lingxia_error::Error> {
        let id = id.trim();
        if id.is_empty() {
            return Err(lingxia_error::Error::invalid_arg(
                "shell surface id must not be empty",
            ));
        }
        window_controller(PRIMARY_WINDOW, &self.platform)
            .set_managed_surface_visible(id, visible, role, edge)
            .await?;
        if role.is_some() {
            if self.has_surface(id) {
                self.push_surface_floats(id);
            } else if let Some(owner) = surface_owner_appid(id)
                .as_deref()
                .and_then(crate::lxapp::try_get)
            {
                owner.push_surface_floats(id);
            }
            self.ask_for_floors();
        }
        Ok(())
    }

    /// Whether a page lies over others, as a sheet, drawer or dialog: by the role its surface has
    /// in the window now, else by where its lxapp is open.
    pub(crate) fn page_floats(&self, page_instance_id: &str) -> bool {
        let hosting = self.state.lock().ok().and_then(|state| {
            let surfaces = state.surfaces.lock().ok()?;
            surfaces
                .iter()
                .find(|(_, record)| {
                    record.content_page_instance_id.as_deref() == Some(page_instance_id)
                })
                .map(|(id, _)| id.clone())
        });
        hosting
            .and_then(|id| self.surface_floats(&id))
            .unwrap_or_else(|| self.current_open_region() == Some(LxAppOpenRegion::Sheet))
    }

    /// Whether surface `id` lies over others now, and not over the whole window. `None` without
    /// such a surface.
    pub(crate) fn surface_floats(&self, id: &str) -> Option<bool> {
        let (opened_as, covers_window) = {
            let state = self.state.lock().ok()?;
            let surfaces = state.surfaces.lock().ok()?;
            let record = surfaces.get(id)?;
            (record.role, record.covers_window)
        };
        let role = window_controller(PRIMARY_WINDOW, &self.platform).managed_surface_role(id);
        Some(role.unwrap_or(opened_as) == lingxia_surface::Role::Float && !covers_window)
    }

    /// The page surface `id` hosts.
    pub(crate) fn surface_page(&self, id: &str) -> Option<crate::page::PageInstance> {
        let page = {
            let state = self.state.lock().ok()?;
            let surfaces = state.surfaces.lock().ok()?;
            surfaces.get(id)?.content_page_instance_id.clone()?
        };
        self.get_page_by_instance_id_str(&page)
    }

    /// The surface that hosts page `page_instance_id`.
    pub(crate) fn surface_of_page(&self, page_instance_id: &str) -> Option<String> {
        let state = self.state.lock().ok()?;
        let surfaces = state.surfaces.lock().ok()?;
        surfaces
            .iter()
            .find(|(_, record)| {
                record.content_page_instance_id.as_deref() == Some(page_instance_id)
            })
            .map(|(id, _)| id.clone())
    }

    /// Tell the page surface `id` hosts whether it floats.
    fn push_surface_floats(&self, id: &str) {
        if let Some(page) = self.surface_page(id) {
            page.push_floats();
        }
    }

    /// Destroy a managed surface by runtime id. The stable root main rejects
    /// this operation; providers report unknown ids as errors.
    pub async fn close_shell_managed_surface(
        &self,
        surface_id: &str,
        role: Option<SurfaceRole>,
    ) -> Result<(), lingxia_error::Error> {
        let surface_id = surface_id.trim();
        if surface_id.is_empty() {
            return Err(lingxia_error::Error::invalid_arg(
                "surface id must not be empty",
            ));
        }
        window_controller(PRIMARY_WINDOW, &self.platform)
            .close_managed_surface(surface_id, role)
            .await
    }

    /// Open or focus a declared native capability. An instance key is trimmed
    /// and must contain 1 to 128 UTF-8 bytes; equal keys are serialized and
    /// resolve to the same live surface.
    pub async fn open_shell_native_surface(
        &self,
        declaration_id: &str,
        instance_key: Option<&str>,
        role: Option<SurfaceRole>,
        edge: Option<&str>,
    ) -> Result<ManagedNativeSurface, lingxia_error::Error> {
        let declaration_id = declaration_id.trim();
        if declaration_id.is_empty() {
            return Err(lingxia_error::Error::invalid_arg(
                "surface declaration id must not be empty",
            ));
        }
        let instance_key = instance_key.map(str::trim);
        if instance_key.is_some_and(|key| key.is_empty() || key.len() > 128) {
            return Err(lingxia_error::Error::invalid_arg(
                "instance key must contain 1 to 128 UTF-8 bytes",
            ));
        }
        window_controller(PRIMARY_WINDOW, &self.platform)
            .open_managed_native_surface(declaration_id, instance_key, role, edge)
            .await
    }

    /// Mirror a host-declared aside (e.g. the assistant/terminal attach-panel)
    /// into the window's surface graph so the core's DerivedLayout reflects it
    /// and the derived layout includes host surfaces. Owner is `Host`
    /// (window-scoped, not page/lxapp).
    pub fn register_host_aside(&self, surface_id: &str, edge: &str) {
        let surface_id = surface_id.trim();
        if surface_id.is_empty() {
            return;
        }
        window_controller(PRIMARY_WINDOW, &self.platform).register_host_aside(
            surface_id,
            lingxia_surface::SurfaceContent::Lxapp {
                app_id: surface_id.to_string(),
                path: None,
            },
            edge,
            self.root_main_node(),
        );
    }

    /// Mirror a host aside whose stable surface id differs from its content
    /// identity, such as the shell-owned terminal surface.
    pub fn register_host_aside_content(&self, surface_id: &str, content_id: &str, edge: &str) {
        let surface_id = surface_id.trim();
        let content_id = content_id.trim();
        if surface_id.is_empty() || content_id.is_empty() {
            return;
        }
        window_controller(PRIMARY_WINDOW, &self.platform).register_host_aside(
            surface_id,
            lingxia_surface::SurfaceContent::Native {
                capability: content_id.to_string(),
                instance_key: None,
            },
            edge,
            self.root_main_node(),
        );
    }

    /// Mirror a declared lxapp panel whose surface id is not the lxapp's id.
    pub fn register_host_lxapp_aside(&self, surface_id: &str, app_id: &str, edge: &str) {
        let surface_id = surface_id.trim();
        let app_id = app_id.trim();
        if surface_id.is_empty() || app_id.is_empty() {
            return;
        }
        window_controller(PRIMARY_WINDOW, &self.platform).register_host_aside(
            surface_id,
            lingxia_surface::SurfaceContent::Lxapp {
                app_id: app_id.to_string(),
                path: None,
            },
            edge,
            self.root_main_node(),
        );
    }

    pub fn register_host_native_aside_declaration(
        &self,
        surface_id: &str,
        capability: &str,
        edge: &str,
    ) {
        let surface_id = surface_id.trim();
        let capability = capability.trim();
        if surface_id.is_empty() || capability.is_empty() {
            return;
        }
        window_controller(PRIMARY_WINDOW, &self.platform)
            .register_native_aside_declaration(surface_id, capability, edge);
    }

    /// Make this lxapp's main the active (primary) main in the window graph,
    /// seeding its root `main` node if absent, then commit. The commit pushes a
    /// `present_layout` carrying the new `activeMainId`, which the skin reconciler
    /// uses to attach this lxapp's content to the primary area. The skin must NOT
    /// drive the switch imperatively — it routes the switch through here so the
    /// graph stays the single source of truth.
    pub fn set_active_main(&self) {
        self.set_active_main_in_graph();
        // The shown main is the current lxapp, or eval and surface-close
        // routing keep targeting the app opened last.
        mark_lxapp_active(&self.appid);
    }

    /// `set_active_main` without moving the lxapp stack, for an open that
    /// has not reached `on_lxapp_opened` yet: that callback reads the stack
    /// top to send the outgoing app `onHide`, then moves the stack itself.
    pub(crate) fn set_active_main_in_graph(&self) {
        if is_registered_owner(&self.appid) {
            return;
        }
        let title = self.listing_name();
        window_controller(PRIMARY_WINDOW, &self.platform).set_active_main(
            &self.appid,
            &title,
            self.root_main_node(),
        );
    }

    /// Show this lxapp's main in place of the one in front, for an open the
    /// graph switches before any page instance: the switch makes this lxapp
    /// current, so the outgoing one gets the `onHide` `on_lxapp_opened` would
    /// have sent it.
    pub(crate) fn switch_main_to_this(
        &self,
        open_mode: lingxia_platform::traits::app_runtime::LxAppOpenMode,
    ) {
        let previous_appid = get_current_lxapp().0;
        if open_mode != lingxia_platform::traits::app_runtime::LxAppOpenMode::Sheet
            && !previous_appid.is_empty()
            && previous_appid != self.appid
            && let Some(previous) = try_get(&previous_appid)
        {
            let args = crate::lifecycle::AppServiceEventReason::SwitchAway.to_args();
            let _ = previous.appservice_notify(AppServiceEvent::OnHide, Some(args));
            if let Some(manager) = get_lxapps_manager() {
                manager.make_current(&self.appid);
            }
        }
        self.set_active_main_in_graph();
    }

    /// Explicitly bring this main provider to the front. Unlike the startup
    /// publication above, this one-shot intent may replace a browser that is
    /// physically covering an already-active lxapp graph node.
    pub fn activate_main(&self) {
        self.activate_main_as(!self.is_active_main());
    }

    /// [`Self::activate_main`] behind an open, which made this the active main already.
    pub(crate) fn activate_main_as(&self, newly_shown: bool) {
        if is_registered_owner(&self.appid) {
            return;
        }
        self.platform
            .request_lxapp_main_activation(&self.appid, newly_shown);
        self.set_active_main_in_graph();
    }

    /// Whether a desktop window's main area shows this lxapp.
    pub(crate) fn is_active_main(&self) -> bool {
        self.desktop_active_main_appid().flatten().as_ref() == Some(&self.appid)
    }

    /// Whether `id` names a surface the host declared: a `lingxia.yaml` panel
    /// item or a registered native declaration.
    pub fn is_declared_shell_surface(&self, id: &str) -> bool {
        let id = id.trim();
        !id.is_empty()
            && (window_controller(PRIMARY_WINDOW, &self.platform)
                .native_declaration_capability(id)
                .is_some()
                || lingxia_host_config::app_config()
                    .and_then(|config| config.panels.as_ref())
                    .is_some_and(|panels| panels.items.iter().any(|item| item.id == id)))
    }

    /// The live surface of a declaration's keyed instance.
    pub fn declared_instance_surface_id(&self, declaration_id: &str, key: &str) -> Option<String> {
        let controller = window_controller(PRIMARY_WINDOW, &self.platform);
        let capability = controller.native_declaration_capability(declaration_id.trim())?;
        controller.native_instance_surface_id(&capability, key.trim())
    }

    /// Who a live surface is, for test automation: the lxapp it shows, the
    /// declaration it came from, and that declaration's instance key.
    pub fn shell_surface_identity(&self, surface_id: &str) -> Option<ShellSurfaceIdentity> {
        let controller = window_controller(PRIMARY_WINDOW, &self.platform);
        let content = controller.surface_content(surface_id)?;
        let mut identity = ShellSurfaceIdentity::default();
        match content {
            lingxia_surface::SurfaceContent::Lxapp { app_id, .. }
            | lingxia_surface::SurfaceContent::Page { app_id, .. } => {
                identity.app_id = Some(app_id);
            }
            lingxia_surface::SurfaceContent::Native {
                capability,
                instance_key: Some(key),
            } => {
                identity.declaration = controller.native_declaration_for_capability(&capability);
                identity.key = Some(key);
            }
            _ => {}
        }
        if identity.declaration.is_none() && self.is_declared_shell_surface(surface_id) {
            identity.declaration = Some(surface_id.to_string());
        }
        Some(identity)
    }

    /// Whether this app is live as a surface of its own, rather than only
    /// inside another surface's app navigation.
    pub fn owns_shell_surface(&self) -> bool {
        let controller = window_controller(PRIMARY_WINDOW, &self.platform);
        match self.current_open_region() {
            None | Some(LxAppOpenRegion::Sheet) => false,
            Some(LxAppOpenRegion::Aside) => true,
            Some(LxAppOpenRegion::Main) => {
                controller.managed_surface_role(&self.appid) == Some(SurfaceRole::Main)
                    || controller.switcher_snapshot().root_surface_id.is_none()
            }
        }
    }

    /// Move this live lxapp to `region` without restarting it, for an API
    /// open that names the other role. A no-op when it is already there.
    pub fn move_to_region(
        &self,
        region: LxAppOpenRegion,
        edge: Option<&str>,
    ) -> Result<(), lingxia_error::Error> {
        self.move_to_region_on(self.platform.lxapp_region_moves(), region, edge)
    }

    pub(super) fn move_to_region_on(
        &self,
        moves: LxAppRegionMoves,
        region: LxAppOpenRegion,
        edge: Option<&str>,
    ) -> Result<(), lingxia_error::Error> {
        if moves == LxAppRegionMoves::Unsupported {
            return Err(lingxia_error::Error::not_supported(
                "this host cannot move a live lxapp between main and aside",
            ));
        }
        // The shell's own move re-enters the drag entry points, which take
        // this guard themselves.
        let _guard = (moves == LxAppRegionMoves::FromPlan).then(|| self.lock_presentation());
        let current = self.current_open_region().ok_or_else(|| {
            lingxia_error::Error::not_found(format!("lxapp is not open: {}", self.appid))
        })?;
        if current == region {
            return Ok(());
        }
        let controller = window_controller(PRIMARY_WINDOW, &self.platform);
        match region {
            LxAppOpenRegion::Aside => {
                if controller.is_root_main(&self.appid) {
                    return Err(lingxia_error::Error::invalid_state(
                        "the stable root main surface cannot change role",
                    )
                    .with_reason("rootSurfaceLocked"));
                }
                if controller.managed_surface_role(&self.appid) != Some(SurfaceRole::Main) {
                    // A shell with mains that does not list this app shows it
                    // inside another surface's app navigation.
                    return Err(
                        if controller.switcher_snapshot().root_surface_id.is_some() {
                            lingxia_error::Error::invalid_state(format!(
                                "lxapp '{}' is open only inside another surface's app navigation",
                                self.appid
                            ))
                            .with_reason("appOpenInOtherRole")
                        } else {
                            lingxia_error::Error::not_supported(
                                "this host cannot move a live lxapp out of main",
                            )
                        },
                    );
                }
            }
            LxAppOpenRegion::Main => {
                let panel = self.open_panel_id().unwrap_or_else(|| self.appid.clone());
                if controller.managed_surface_role(&panel) != Some(SurfaceRole::Aside) {
                    return Err(lingxia_error::Error::not_supported(
                        "this host cannot move a live aside into main",
                    ));
                }
            }
            LxAppOpenRegion::Sheet => {
                return Err(lingxia_error::Error::not_supported(
                    "this host cannot move a live lxapp into a sheet",
                ));
            }
        }
        let edge = edge.unwrap_or("").trim();
        match moves {
            LxAppRegionMoves::Shell => {
                let to = if region == LxAppOpenRegion::Main {
                    Region::Main
                } else {
                    Region::Aside {
                        edge: (!edge.is_empty()).then(|| edge.to_string()),
                    }
                };
                self.platform.move_app_region(&self.appid, to)
            }
            _ => match region {
                LxAppOpenRegion::Main => self.promote_aside_to_main_guarded(),
                LxAppOpenRegion::Aside => self.demote_main_to_aside_guarded(edge),
                LxAppOpenRegion::Sheet => unreachable!("sheet move rejected above"),
            },
        }
    }

    /// The open guard for a move a UI thread started. It never waits: an open
    /// holding the guard may itself be waiting on that UI thread.
    fn try_presentation_guard(&self) -> Result<super::Presenting<'_>, lingxia_error::Error> {
        let lock = match self.presentation_open_lock.try_lock() {
            Ok(guard) => guard,
            Err(std::sync::TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
            Err(std::sync::TryLockError::WouldBlock) => {
                return Err(lingxia_error::Error::invalid_state(format!(
                    "lxapp '{}' is being opened or moved",
                    self.appid
                )));
            }
        };
        Ok(super::Presenting {
            app: self,
            lock: Some(lock),
        })
    }

    /// Move this lxapp's live aside presentation into the main region without
    /// restarting it: Logic, the page stack and every WebView stay as they
    /// are, and the platform re-hosts the current page in the main area.
    pub fn promote_aside_to_main(&self) -> Result<(), lingxia_error::Error> {
        let _guard = self.try_presentation_guard()?;
        self.promote_aside_to_main_guarded()
    }

    fn promote_aside_to_main_guarded(&self) -> Result<(), lingxia_error::Error> {
        let controller = window_controller(PRIMARY_WINDOW, &self.platform);
        let surface_id = self
            .open_panel_id()
            .filter(|id| controller.managed_surface_role(id) == Some(SurfaceRole::Aside))
            .ok_or_else(|| {
                lingxia_error::Error::invalid_arg(format!(
                    "lxapp '{}' is not open as an aside",
                    self.appid
                ))
            })?;
        let previous_startup = {
            let mut state = self.state.lock().unwrap_or_else(|err| err.into_inner());
            let previous = (
                state.startup_options.open_mode,
                std::mem::take(&mut state.startup_options.panel_id),
            );
            state.open_region = Some(LxAppOpenRegion::Main);
            state.startup_options.open_mode =
                lingxia_platform::traits::app_runtime::LxAppOpenMode::Normal;
            previous
        };

        let previous_appid = get_current_lxapp().0;
        if let Some(manager) = get_lxapps_manager() {
            manager.remove_from_stack(&self.appid);
            manager.push_lxapp_stack(self.appid.clone());
        }

        self.platform
            .request_lxapp_main_activation(&self.appid, true);
        if !controller.promote_aside_to_main(
            &surface_id,
            &self.listing_name(),
            self.root_main_node(),
        ) {
            if let Some(manager) = get_lxapps_manager() {
                manager.remove_from_stack(&self.appid);
            }
            self.roll_back_region(
                LxAppOpenRegion::Main,
                LxAppOpenRegion::Aside,
                previous_startup,
            );
            return Err(lingxia_error::Error::invalid_arg(format!(
                "surface '{surface_id}' is no longer an aside"
            )));
        }

        if !previous_appid.is_empty()
            && previous_appid != self.appid
            && let Some(previous) = try_get(&previous_appid)
        {
            let args = crate::lifecycle::AppServiceEventReason::SwitchAway.to_args();
            let _ = previous.appservice_notify(AppServiceEvent::OnHide, Some(args));
        }
        Ok(())
    }

    /// Move this lxapp's live main presentation into the side panel without
    /// restarting it — the mirror of `promote_aside_to_main`: Logic, the page
    /// stack and every WebView stay as they are, and the platform re-hosts
    /// the current page in the panel. An empty `edge` keeps the panel where
    /// it is. The root main never moves.
    pub fn demote_main_to_aside(&self, edge: &str) -> Result<(), lingxia_error::Error> {
        let _guard = self.try_presentation_guard()?;
        self.demote_main_to_aside_guarded(edge)
    }

    fn demote_main_to_aside_guarded(&self, edge: &str) -> Result<(), lingxia_error::Error> {
        let controller = window_controller(PRIMARY_WINDOW, &self.platform);
        if self.current_open_region() != Some(LxAppOpenRegion::Main)
            || controller.managed_surface_role(&self.appid) != Some(SurfaceRole::Main)
        {
            return Err(lingxia_error::Error::invalid_arg(format!(
                "lxapp '{}' is not open as a main",
                self.appid
            )));
        }
        if controller.is_root_main(&self.appid) {
            return Err(lingxia_error::Error::invalid_state(
                "the stable root main surface cannot change role",
            )
            .with_reason("rootSurfaceLocked"));
        }
        let previous_startup = {
            let mut state = self.state.lock().unwrap_or_else(|err| err.into_inner());
            let previous = (
                state.startup_options.open_mode,
                std::mem::replace(&mut state.startup_options.panel_id, self.appid.clone()),
            );
            state.open_region = Some(LxAppOpenRegion::Aside);
            state.startup_options.open_mode =
                lingxia_platform::traits::app_runtime::LxAppOpenMode::Panel;
            previous
        };
        let Some(successor) = controller.demote_main_to_aside(&self.appid, edge) else {
            self.roll_back_region(
                LxAppOpenRegion::Aside,
                LxAppOpenRegion::Main,
                previous_startup,
            );
            return Err(lingxia_error::Error::invalid_arg(format!(
                "surface '{}' is no longer a main",
                self.appid
            )));
        };
        // An aside is not in the main navigation stack; the successor the
        // graph chose becomes the current lxapp, as after a close.
        if let Some(manager) = get_lxapps_manager() {
            manager.remove_from_stack(&self.appid);
            if let Some(successor) = &successor {
                manager.remove_from_stack(successor);
                manager.push_lxapp_stack(successor.clone());
            }
        }
        if let Some(successor) = successor {
            self.platform
                .request_lxapp_main_activation(&successor, false);
        }
        Ok(())
    }

    /// Undo a refused move, but only while the region still holds what the
    /// move wrote: a close that landed meanwhile must not be revived.
    pub(super) fn roll_back_region(
        &self,
        wrote: LxAppOpenRegion,
        previous: LxAppOpenRegion,
        previous_startup: (lingxia_platform::traits::app_runtime::LxAppOpenMode, String),
    ) {
        let mut state = self.state.lock().unwrap_or_else(|err| err.into_inner());
        if state.open_region != Some(wrote) {
            return;
        }
        state.open_region = Some(previous);
        (
            state.startup_options.open_mode,
            state.startup_options.panel_id,
        ) = previous_startup;
    }

    pub fn replace_host_mains(
        &self,
        registrations: Vec<HostMainSurfaceRegistration>,
    ) -> Result<lingxia_surface::SurfaceSwitcherSnapshot, lingxia_error::Error> {
        window_controller(PRIMARY_WINDOW, &self.platform).replace_host_mains(registrations)
    }

    /// The page the host configuration declares this lxapp to start at as a main.
    pub(crate) fn declared_start(&self) -> Option<String> {
        let controller = window_controller(PRIMARY_WINDOW, &self.platform);
        let starts = controller.declared_starts.lock().unwrap();
        starts.get(&self.appid).cloned()
    }

    pub fn open_host_main(
        &self,
        registration: HostMainSurfaceRegistration,
    ) -> Result<lingxia_surface::SurfaceSwitcherSnapshot, lingxia_error::Error> {
        window_controller(PRIMARY_WINDOW, &self.platform).open_host_main(registration)
    }

    /// Give main browser tab `tab_id` its main in the window's graph, unselected: the
    /// graph belongs to the window, so the lxapp that opened the tab is only metadata.
    /// `false` when the window has no main yet (a browser-only host): a tab never becomes the
    /// root.
    pub fn add_browser_main(
        &self,
        tab_id: &str,
        initial_url: &str,
    ) -> Result<bool, lingxia_error::Error> {
        let surface = browser_main_surface(tab_id, initial_url);
        let presentation = lingxia_surface::SurfacePresentation::for_content(&surface.content);
        window_controller(PRIMARY_WINDOW, &self.platform).add_main(surface, presentation)
    }

    /// Remove main browser tab `tab_id`'s main; the graph selects the next main when it
    /// was the active one.
    pub fn remove_browser_main(&self, tab_id: &str) {
        let controller = window_controller(PRIMARY_WINDOW, &self.platform);
        let id = browser_main_surface_id(tab_id);
        if controller.contains(&id) {
            controller.close(&id, "closed");
        }
    }

    pub fn set_active_main_surface(&self, surface_id: &str) -> bool {
        let surface_id = surface_id.trim();
        if surface_id.is_empty() {
            return false;
        }
        let controller = window_controller(PRIMARY_WINDOW, &self.platform);
        if !controller.set_active_main_surface(surface_id) {
            return false;
        }
        if let Some(
            lingxia_surface::SurfaceContent::Lxapp { app_id, .. }
            | lingxia_surface::SurfaceContent::Page { app_id, .. },
        ) = controller.main_surface_content(surface_id)
        {
            mark_lxapp_active(&app_id);
        }
        true
    }

    /// The lxapp the desktop window's active main shows: `None` where no host
    /// drives the graph (mobile) or no main is active, `Some(None)` for a
    /// browser or native main.
    pub(crate) fn desktop_active_main_appid(&self) -> Option<Option<String>> {
        if !self
            .platform
            .capabilities()
            .presentation
            .host_drives_switcher
        {
            return None;
        }
        let controller = window_controller(PRIMARY_WINDOW, &self.platform);
        let active = controller.switcher_snapshot().active_surface_id?;
        Some(match controller.main_surface_content(&active) {
            Some(
                lingxia_surface::SurfaceContent::Lxapp { app_id, .. }
                | lingxia_surface::SurfaceContent::Page { app_id, .. },
            ) => Some(app_id),
            _ => None,
        })
    }

    pub(crate) fn has_desktop_window(&self) -> bool {
        is_desktop_window(&self.platform)
    }

    /// A desktop host's window came into sight or left it: minimized, hidden, on another desktop
    /// or behind a locked screen. The lxapp in front hears of it, whichever the host names, and
    /// so does every one shown beside or over it.
    pub fn host_window_seen(&self, seen: bool) {
        let front_told = self.front_main_seen(seen);
        crate::lxapp::runtime_ops::tell_host_seen(&self.appid, seen, front_told);
    }

    /// Open as a main of a desktop window. The macOS host brings the mains it declares up itself,
    /// home among them, with no open that claims a region.
    pub(crate) fn is_desktop_main(&self) -> bool {
        self.has_desktop_window()
            && match self.current_open_region() {
                Some(region) => region == LxAppOpenRegion::Main,
                None => {
                    self.is_opened()
                        && has_main_of(
                            window_controller(PRIMARY_WINDOW, &self.platform)
                                .manager
                                .lock()
                                .unwrap()
                                .graph(),
                            &self.appid,
                        )
                }
            }
    }

    /// [`Self::host_window_seen`] for the lxapp in front only. `false` when there is none.
    pub fn front_main_seen(&self, seen: bool) -> bool {
        self.has_desktop_window()
            && window_controller(PRIMARY_WINDOW, &self.platform).window_seen(seen)
    }

    /// What a commit does for a new main in front. The one window of a test process may be a
    /// phone's, which follows none.
    #[cfg(test)]
    pub(crate) fn takes_front(&self) {
        let window = window_controller(PRIMARY_WINDOW, &self.platform);
        let mut front = window.front.lock().unwrap();
        front.main = Some(FrontMain {
            app: Some(self.appid.clone()),
        });
        front.shown_later = true;
        front.show_if_seen();
    }

    /// This lxapp is a main of a desktop window with another main in front.
    pub(crate) fn is_behind_another_main(&self) -> bool {
        self.is_desktop_main()
            && self
                .desktop_active_main_appid()
                .is_some_and(|front| front.as_deref() != Some(&self.appid))
    }

    /// This lxapp is a main of a desktop window and comes in front, or is about to, where nobody
    /// can see it.
    pub(crate) fn enters_unseen(&self) -> bool {
        self.is_desktop_main()
            && window_controller(PRIMARY_WINDOW, &self.platform).hides_entrance_of(&self.appid)
    }

    /// This lxapp is a main of a desktop window that is minimized, hidden or on another desktop.
    pub(crate) fn is_in_window_out_of_sight(&self) -> bool {
        self.is_desktop_main()
            && window_controller(PRIMARY_WINDOW, &self.platform)
                .front
                .lock()
                .unwrap()
                .out_of_sight
    }

    pub fn surface_switcher_snapshot(&self) -> lingxia_surface::SurfaceSwitcherSnapshot {
        window_controller(PRIMARY_WINDOW, &self.platform).switcher_snapshot()
    }

    pub fn main_surface_content(
        &self,
        surface_id: &str,
    ) -> Option<lingxia_surface::SurfaceContent> {
        let surface_id = surface_id.trim();
        (!surface_id.is_empty())
            .then(|| {
                window_controller(PRIMARY_WINDOW, &self.platform).main_surface_content(surface_id)
            })
            .flatten()
    }

    pub fn shell_surface_menu(
        &self,
        surface_id: &str,
    ) -> Option<lingxia_shell::SurfaceMenuSnapshot> {
        self.shell_surface_menu_in_rows(surface_id, &[])
    }

    /// The menu of a main-area row, its close family counted over `rows`:
    /// every main-area row the sidebar shows, browser tabs included, in
    /// order. Empty `rows` counts the graph's mains only.
    pub fn shell_surface_menu_in_rows(
        &self,
        surface_id: &str,
        rows: &[lingxia_shell::MainRow],
    ) -> Option<lingxia_shell::SurfaceMenuSnapshot> {
        let surface_id = surface_id.trim();
        if surface_id.is_empty() {
            return None;
        }
        let parts = match self.main_surface_content(surface_id) {
            Some(lingxia_surface::SurfaceContent::Lxapp { app_id, .. }) => crate::try_get(&app_id)
                .map(|app| {
                    let info = app.get_lxapp_info();
                    let header = lxapp_surface_menu_header(
                        &app_id,
                        &app.listing_name(),
                        &info.version,
                        &info.release_type,
                    );
                    let pinned = !app.is_home_lxapp
                        && lingxia_shell::is_pinned(&lingxia_shell::ShellPinTarget::Lxapp {
                            key: app_id.clone(),
                        })
                        .unwrap_or(false);
                    let actions = app.more_actions();
                    let generation = actions.generation;
                    let more_actions = actions
                        .items
                        .into_iter()
                        .enumerate()
                        .map(|(index, item)| {
                            lingxia_shell::SurfaceMenuItem::external(
                                app_id.clone(),
                                generation,
                                index.to_string(),
                                item.label,
                                (!item.icon_path.trim().is_empty()).then_some(item.icon_path),
                            )
                        })
                        .collect::<Vec<_>>();
                    lxapp_switcher_menu_parts(header, app.is_home_lxapp, pinned, more_actions)
                })
                .unwrap_or_default(),
            _ => lingxia_shell::SurfaceMenuParts::default(),
        };
        window_controller(PRIMARY_WINDOW, &self.platform).surface_menu(surface_id, parts, rows)
    }

    pub fn perform_shell_surface_menu_intent(
        &self,
        intent: lingxia_shell::SurfaceMenuIntent,
    ) -> HostSurfaceMenuExecution {
        if let Some(execution) = self.dispatch_provider_surface_menu_intent(&intent) {
            return execution;
        }
        window_controller(PRIMARY_WINDOW, &self.platform).perform_surface_menu_intent(intent)
    }

    /// Lxapp MoreActions and restart/cache live on the provider, not the
    /// surface graph. Both the sync and deferred host paths must run this
    /// before the graph-only interpreter, or sidebar menu items appear
    /// and then do nothing.
    fn dispatch_provider_surface_menu_intent(
        &self,
        intent: &lingxia_shell::SurfaceMenuIntent,
    ) -> Option<HostSurfaceMenuExecution> {
        if matches!(
            &intent.action,
            lingxia_shell::SurfaceMenuAction::Information {}
        ) {
            return Some(HostSurfaceMenuExecution {
                accepted: false,
                removed_surface_ids: Vec::new(),
                snapshot: self.surface_switcher_snapshot(),
            });
        }
        if matches!(
            &intent.action,
            lingxia_shell::SurfaceMenuAction::Switcher {
                action: lingxia_shell::SurfaceMenuBuiltinAction::MoveToAside
            }
        ) {
            let snapshot = self.surface_switcher_snapshot();
            let closable = snapshot
                .items
                .iter()
                .find(|item| item.surface_id == intent.surface_id)
                .is_some_and(|item| item.closable);
            let target_app = (snapshot.revision == intent.revision && closable)
                .then(|| self.main_surface_content(&intent.surface_id))
                .flatten()
                .and_then(|content| match content {
                    lingxia_surface::SurfaceContent::Lxapp { app_id, .. } => {
                        crate::try_get(&app_id)
                    }
                    _ => None,
                });
            if let Some(app) = target_app {
                let accepted = app.demote_main_to_aside("").is_ok();
                return Some(HostSurfaceMenuExecution {
                    accepted,
                    removed_surface_ids: Vec::new(),
                    snapshot: self.surface_switcher_snapshot(),
                });
            }
            if snapshot.revision != intent.revision || !closable {
                return Some(HostSurfaceMenuExecution::rejected(snapshot));
            }
        }
        if let lingxia_shell::SurfaceMenuAction::Lxapp { action } = &intent.action {
            let action = *action;
            let snapshot = self.surface_switcher_snapshot();
            let target = (snapshot.revision == intent.revision)
                .then(|| self.main_surface_content(&intent.surface_id))
                .flatten()
                .and_then(|content| match content {
                    lingxia_surface::SurfaceContent::Lxapp { app_id, .. } => {
                        crate::try_get(&app_id)
                    }
                    _ => None,
                });
            let Some(app) = target else {
                return Some(HostSurfaceMenuExecution {
                    accepted: false,
                    removed_surface_ids: Vec::new(),
                    snapshot,
                });
            };
            if let lingxia_shell::LxappSurfaceMenuAction::Pin
            | lingxia_shell::LxappSurfaceMenuAction::Unpin = action
            {
                let pin = matches!(action, lingxia_shell::LxappSurfaceMenuAction::Pin);
                // A full Pin grid is refused here; the platform that wants to
                // say so checks the limit before sending the intent.
                let accepted = !app.is_home_lxapp
                    && lingxia_shell::set_pinned(
                        lingxia_shell::ShellPinTarget::Lxapp {
                            key: app.appid.clone(),
                        },
                        pin,
                    )
                    .is_ok();
                return Some(HostSurfaceMenuExecution {
                    accepted,
                    removed_surface_ids: Vec::new(),
                    snapshot: self.surface_switcher_snapshot(),
                });
            }
            if matches!(action, lingxia_shell::LxappSurfaceMenuAction::OpenInSide) {
                // The live main moves beside the main: Logic, page stack and
                // WebViews stay; the committed plan docks it.
                let accepted = match app.demote_main_to_aside("") {
                    Ok(()) => true,
                    Err(error) => {
                        warn!("Failed to move the lxapp main into the side panel: {error}")
                            .with_appid(app.appid.clone());
                        false
                    }
                };
                return Some(HostSurfaceMenuExecution {
                    accepted,
                    removed_surface_ids: Vec::new(),
                    snapshot: self.surface_switcher_snapshot(),
                });
            }
            if matches!(action, lingxia_shell::LxappSurfaceMenuAction::Uninstall) {
                if app.is_home_lxapp {
                    return Some(HostSurfaceMenuExecution {
                        accepted: false,
                        removed_surface_ids: Vec::new(),
                        snapshot,
                    });
                }
                // Drop the switcher row before the runtime goes away. Shutdown
                // alone leaves the surface active, and the shell then tries to
                // present an lxapp that is no longer ready.
                let removed = self
                    .close_main_surface_deferred(&intent.surface_id, "uninstall")
                    .into_removed();
                let snapshot = self.surface_switcher_snapshot();
                if removed.is_empty() {
                    return Some(HostSurfaceMenuExecution {
                        accepted: false,
                        removed_surface_ids: removed,
                        snapshot,
                    });
                }
                let app_id = app.appid.clone();
                let accepted = std::thread::Builder::new()
                    .name(format!("lingxia-lxapp-uninstall-{app_id}"))
                    .spawn(move || {
                        if !app.on_lxapp_event(
                            crate::LxAppUiEventType::CapsuleClick,
                            "uninstall".to_string(),
                        ) {
                            warn!("Failed to uninstall lxapp from the sidebar").with_appid(app_id);
                        }
                    })
                    .is_ok();
                return Some(HostSurfaceMenuExecution {
                    accepted,
                    removed_surface_ids: removed,
                    snapshot,
                });
            }
            let clear_cache = matches!(
                action,
                lingxia_shell::LxappSurfaceMenuAction::CleanCacheRestart
            );
            let app_id = app.appid.clone();
            let accepted = std::thread::Builder::new()
                .name(format!("lingxia-lxapp-restart-{app_id}"))
                .spawn(move || {
                    let result = (|| {
                        if clear_cache {
                            app.clear_user_cache()?;
                        }
                        app.cold_restart()
                    })();
                    if let Err(error) = result {
                        warn!("Failed to run lxapp surface maintenance: {error}")
                            .with_appid(app_id);
                    }
                })
                .is_ok();
            return Some(HostSurfaceMenuExecution {
                accepted,
                removed_surface_ids: Vec::new(),
                snapshot,
            });
        }
        if let lingxia_shell::SurfaceMenuAction::External {
            namespace,
            generation,
            action_id,
        } = &intent.action
        {
            let snapshot = self.surface_switcher_snapshot();
            let accepted = snapshot.revision == intent.revision
                && self
                    .main_surface_content(&intent.surface_id)
                    .is_some_and(|content| {
                        matches!(
                            content,
                            lingxia_surface::SurfaceContent::Lxapp { app_id, .. }
                                if app_id == *namespace
                        )
                    })
                && action_id
                    .parse::<usize>()
                    .ok()
                    .zip(crate::try_get(namespace))
                    .is_some_and(|(index, app)| app.activate_more_action(*generation, index));
            return Some(HostSurfaceMenuExecution {
                accepted,
                removed_surface_ids: Vec::new(),
                snapshot,
            });
        }
        None
    }

    #[doc(hidden)]
    pub fn perform_shell_surface_menu_intent_deferred(
        &self,
        intent: lingxia_shell::SurfaceMenuIntent,
    ) -> HostSurfaceMenuExecution {
        if let Some(execution) = self.dispatch_provider_surface_menu_intent(&intent) {
            return execution;
        }
        window_controller(PRIMARY_WINDOW, &self.platform)
            .perform_surface_menu_intent_deferred(intent)
    }

    /// The floats of the last plan the platform got.
    #[cfg(test)]
    pub(crate) fn presented_floats(&self) -> Vec<String> {
        let controller = window_controller(PRIMARY_WINDOW, &self.platform);
        let last = controller.last_presented_plan.lock().unwrap();
        last.iter()
            .flat_map(|(_, plan)| plan.floats.iter().map(|float| float.id.clone()))
            .collect()
    }

    #[doc(hidden)]
    pub fn commit_shell_surface_layout(&self) -> bool {
        window_controller(PRIMARY_WINDOW, &self.platform).commit()
    }

    pub fn close_main_surface(
        &self,
        surface_id: &str,
        reason: &str,
    ) -> lingxia_surface::CloseOutcome {
        let surface_id = surface_id.trim();
        if surface_id.is_empty() {
            return lingxia_surface::CloseOutcome::NotFound;
        }
        window_controller(PRIMARY_WINDOW, &self.platform).close(surface_id, reason)
    }

    /// Remove a main from the graph while the platform presents its successor.
    /// The caller must finish by activating the successfully presented main.
    #[doc(hidden)]
    pub fn close_main_surface_deferred(
        &self,
        surface_id: &str,
        reason: &str,
    ) -> lingxia_surface::CloseOutcome {
        let surface_id = surface_id.trim();
        if surface_id.is_empty() {
            return lingxia_surface::CloseOutcome::NotFound;
        }
        window_controller(PRIMARY_WINDOW, &self.platform).close_deferred(surface_id, reason)
    }

    pub fn close_other_main_surfaces(&self, keeping: &str) -> Vec<String> {
        let keeping = keeping.trim();
        if keeping.is_empty() {
            return Vec::new();
        }
        window_controller(PRIMARY_WINDOW, &self.platform).close_other_mains(keeping)
    }

    pub fn close_main_surfaces_after(&self, surface_id: &str) -> Vec<String> {
        let surface_id = surface_id.trim();
        if surface_id.is_empty() {
            return Vec::new();
        }
        window_controller(PRIMARY_WINDOW, &self.platform).close_mains_after(surface_id)
    }

    pub fn update_shell_surface_automatic_title(
        &self,
        surface_id: &str,
        title: Option<&str>,
    ) -> bool {
        let surface_id = surface_id.trim();
        !surface_id.is_empty()
            && window_controller(PRIMARY_WINDOW, &self.platform)
                .update_surface_automatic_title(surface_id, title)
    }

    pub fn rename_shell_surface(&self, surface_id: &str, title: Option<&str>) -> bool {
        let surface_id = surface_id.trim();
        !surface_id.is_empty()
            && window_controller(PRIMARY_WINDOW, &self.platform).rename_surface(surface_id, title)
    }

    /// Remove a host-declared aside from the surface graph.
    pub fn unregister_host_aside(&self, surface_id: &str) {
        let surface_id = surface_id.trim();
        if surface_id.is_empty() {
            return;
        }
        window_controller(PRIMARY_WINDOW, &self.platform).unregister_host_aside(surface_id);
    }

    /// Mirror a platform-shell visibility change into the shared graph.
    pub fn mark_shell_surface_hidden(&self, surface_id: &str) -> bool {
        let surface_id = surface_id.trim();
        !surface_id.is_empty()
            && window_controller(PRIMARY_WINDOW, &self.platform)
                .mark_surface_hidden_from_shell(surface_id)
    }

    pub fn shell_surface_presentation(&self, surface_id: &str) -> Option<&'static str> {
        window_controller(PRIMARY_WINDOW, &self.platform).surface_presentation(surface_id)
    }

    pub fn shell_surface_role(&self, surface_id: &str) -> Option<SurfaceRole> {
        let surface_id = surface_id.trim();
        (!surface_id.is_empty())
            .then(|| {
                window_controller(PRIMARY_WINDOW, &self.platform).managed_surface_role(surface_id)
            })
            .flatten()
    }

    /// Height of the drag strip a `chrome: 'full'` window, or a float over a desktop host's
    /// whole window, keeps above `page`.
    /// The runtime owns that strip, so the page can lay out beneath it without
    /// being able to remove it.
    pub fn full_chrome_drag_strip_inset(&self, page: &PageInstance) -> f64 {
        let host = host_class::host_class();
        let instance_id = page.instance_id_string();
        let Ok(state) = self.state.lock() else {
            return 0.0;
        };
        let surfaces = state
            .surfaces
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        surfaces
            .values()
            .any(|record| {
                record.keeps_drag_strip(host)
                    && record.content_page_instance_id.as_deref() == Some(instance_id.as_str())
            })
            .then(full_chrome_drag_strip_height)
            .unwrap_or(0.0)
    }

    pub fn shell_surface_visible(&self, surface_id: &str) -> Option<bool> {
        let surface_id = surface_id.trim();
        (!surface_id.is_empty())
            .then(|| {
                window_controller(PRIMARY_WINDOW, &self.platform)
                    .managed_surface_visible(surface_id)
            })
            .flatten()
    }

    /// Whether the person can see surface `id`: it is shown, and so is the lxapp a float is of.
    #[cfg(feature = "webview")]
    pub(crate) fn is_surface_on_screen(&self, id: &str) -> bool {
        self.shell_surface_visible(id) == Some(true)
            && !window_controller(PRIMARY_WINDOW, &self.platform).is_float_hidden(id)
    }

    /// Focus a surface in the window graph: an aside-slot tab switch, or a press on
    /// a float. The commit pushes a plan whose slot `activeChild` and order of the
    /// floats follow it. Returns `false` for an unknown id.
    pub fn focus_shell_surface(&self, surface_id: &str) -> bool {
        let surface_id = surface_id.trim();
        if surface_id.is_empty() {
            return false;
        }
        window_controller(PRIMARY_WINDOW, &self.platform).focus_surface(surface_id)
    }

    /// Collapse or restore a whole aside slot from the shell — the region's
    /// "put it away" control. Nothing closes: the slot's children stay open
    /// and reappear when the app opens or focuses one of them again.
    pub fn set_shell_slot_collapsed(&self, kind: &str, collapsed: bool) -> bool {
        let Some(kind) = shell_slot_kind(kind) else {
            return false;
        };
        window_controller(PRIMARY_WINDOW, &self.platform).set_slot_collapsed(kind, collapsed)
    }

    /// Maximize an aside slot over the main area, or restore it (spec §4.6).
    /// The plan marks the slot `maximized` and `overlay`, so skins present it
    /// as they present any overlay; the role and the content are untouched.
    pub fn set_shell_slot_maximized(&self, kind: &str, maximized: bool) -> bool {
        let Some(kind) = shell_slot_kind(kind) else {
            return false;
        };
        window_controller(PRIMARY_WINDOW, &self.platform).set_slot_maximized(kind, maximized)
    }

    /// Take whichever aside slot is maximized back to its dock, before a user
    /// intent to see main that does not select a main through the graph (a
    /// sidebar tab item of the main that is already showing). Selecting a
    /// main restores on its own. Returns whether a slot was maximized.
    pub fn restore_shell_maximized_slot(&self) -> bool {
        window_controller(PRIMARY_WINDOW, &self.platform).restore_maximized_slot()
    }

    /// The keyboard toggle for an aside slot: collapse it when it shows,
    /// restore it when collapsed. `None` when the slot holds nothing.
    pub fn toggle_shell_slot_collapsed(&self, kind: &str) -> Option<bool> {
        let kind = shell_slot_kind(kind)?;
        window_controller(PRIMARY_WINDOW, &self.platform).toggle_slot_collapsed(kind)
    }

    pub fn shell_slot_maximized(&self, kind: &str) -> bool {
        shell_slot_kind(kind).is_some_and(|kind| {
            window_controller(PRIMARY_WINDOW, &self.platform).slot_maximized(kind)
        })
    }

    pub fn shell_slot_collapsed(&self, kind: &str) -> bool {
        shell_slot_kind(kind).is_some_and(|kind| {
            window_controller(PRIMARY_WINDOW, &self.platform).slot_collapsed(kind)
        })
    }

    /// A runtime-driven shutdown leaves the platform no close gesture to report,
    /// so drop this app's switcher rows and asides before it goes away.
    pub(crate) fn close_window_surfaces_for_shutdown(&self) -> Vec<String> {
        self.close_window_surfaces(CloseReason::AppClosed)
    }

    /// Drop this app's switcher rows and asides, as a user's close does, so a
    /// later open presents a fresh surface instead of re-activating a dead one.
    pub(crate) fn close_window_surfaces(&self, reason: CloseReason) -> Vec<String> {
        window_controller(PRIMARY_WINDOW, &self.platform)
            .close_surfaces_presenting(&self.appid, close_reason_str(reason))
    }

    pub fn forget_surface(&self, id: &str) -> bool {
        self.forget_surface_with_reason(id, "user")
    }

    /// Remove a non-root shell Surface while preserving the initiating close
    /// reason for retained JS handles.
    pub fn forget_surface_with_reason(&self, id: &str, reason: &str) -> bool {
        let id = id.trim();
        if id.is_empty() {
            return false;
        }
        let controller = window_controller(PRIMARY_WINDOW, &self.platform);
        if controller.is_root_main(id) {
            return false;
        }
        let removed = self
            .state
            .lock()
            .ok()
            .and_then(|state| state.surfaces.lock().unwrap().remove(id));
        if let Some(record) = &removed {
            dispose_surface_content(record, reason);
        }
        // Windows tells the lxapp in front, which need not own the surface.
        let removed = removed.is_some() || remove_surface_record_from_owner(id, reason);
        // Keep the Adaptive Surface Layout core in sync with removals; the
        // controller re-derives and reconciles aside docking.
        let closed = matches!(
            controller.close(id, reason),
            lingxia_surface::CloseOutcome::Closed { .. }
        );
        if removed || closed {
            self.check_plugin_flow_after_surface_closed(id);
        }
        removed || closed
    }

    /// Report the container width so the core resolves the right `sizeClass`
    /// (with hysteresis). Returns `true` when the `sizeClass` flipped.
    ///
    /// Also seeds the app's root `main` surface into the graph if absent — the
    /// app's own primary content must be the `main`, otherwise asides have no
    /// primary to dock to and arbitration promotes them.
    pub fn set_surface_width(&self, width: f64) -> bool {
        // A sizeClass flip changes the DerivedLayout (e.g. compact folds asides
        // into mainFallback), so on resize the native layout must be reconciled
        // — not just the core state. The controller commits internally only when
        // the sizeClass flips.
        window_controller(PRIMARY_WINDOW, &self.platform).set_width(width, self.root_main_node())
    }

    /// Atomically report window and sidebar widths so admission never
    /// publishes a plan calculated with one stale metric.
    pub fn set_surface_layout_metrics(&self, width: f64, sidebar_width: f64) -> bool {
        window_controller(PRIMARY_WINDOW, &self.platform).set_layout_metrics(
            width,
            Some(sidebar_width),
            self.root_main_node(),
        )
    }

    /// Report the sidebar's current logical width for physical aside
    /// admission. Desktop shells update it on resize/collapse; other hosts
    /// leave the zero default.
    pub fn set_surface_sidebar_width(&self, width: f64) -> bool {
        window_controller(PRIMARY_WINDOW, &self.platform).set_sidebar_width(width)
    }

    /// Report this lxapp presentation's actual viewport. Unlike shell width,
    /// this is measured after sidebar/navbar/aside layout and therefore drives
    /// the content-facing size class (`page.env`, View `env`) (`compact` |
    /// `regular`).
    pub fn set_surface_viewport(&self, width: f64, height: f64) -> bool {
        if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
            return false;
        }
        let viewports = SURFACE_VIEWPORTS.get_or_init(|| std::sync::Mutex::new(HashMap::new()));
        let changed = if let Ok(mut viewports) = viewports.lock() {
            let previous = viewports
                .get(&self.appid)
                .filter(|context| context.session_id == self.session_id());
            let size_class = lingxia_surface::SizeClass::resolve(
                previous.map(|context| context.size_class),
                width,
                lingxia_surface::DEFAULT_HYSTERESIS,
            );
            let next = SurfaceViewportContext {
                session_id: self.session_id(),
                width,
                height,
                size_class,
            };
            let changed = previous.is_none_or(|previous| {
                previous.width != width
                    || previous.height != height
                    || previous.size_class != size_class
            });
            viewports.insert(self.appid.clone(), next);
            changed
        } else {
            false
        };
        if changed {
            notify_surface_context_observer(&self.appid);
        }
        changed
    }

    pub fn surface_viewport(&self) -> Option<(f64, f64, lingxia_surface::SizeClass)> {
        SURFACE_VIEWPORTS
            .get()
            .and_then(|viewports| viewports.lock().ok())
            .and_then(|viewports| viewports.get(&self.appid).copied())
            .filter(|context| context.session_id == self.session_id())
            .map(|context| (context.width, context.height, context.size_class))
    }

    /// The app's root primary, represented as a `main` surface (id = appid).
    fn root_main_node(&self) -> lingxia_surface::Surface {
        use lingxia_surface::{
            Role, Surface as LxSurface, SurfaceContent, SurfaceOwner, SurfaceState,
        };
        LxSurface {
            id: self.appid.clone(),
            role: Role::Main,
            content: SurfaceContent::Lxapp {
                app_id: self.appid.clone(),
                path: None,
            },
            owner: SurfaceOwner::Host,
            placement: Default::default(),
            state: SurfaceState::Mounted,
            float: None,
        }
    }

    /// Snapshot the core's `LayoutPresentationPlan` for this app's window — the
    /// stable, renderable contract the derived layout returns (the
    /// same plan the skin reconciler binds via `present_layout`).
    /// The edge the side panel docks at now (the inline end while it is empty), so
    /// an aside opened into it joins it there.
    pub fn side_panel_edge(&self) -> &'static str {
        match self.side_panel_dock_edge() {
            lingxia_surface::Edge::Left => "left",
            lingxia_surface::Edge::Top => "top",
            lingxia_surface::Edge::Bottom => "bottom",
            lingxia_surface::Edge::Right => "right",
        }
    }

    fn side_panel_dock_edge(&self) -> lingxia_surface::Edge {
        use lingxia_surface::SlotKind;
        self.surface_derived_layout()
            .and_then(|plan| {
                plan.aside_slots
                    .into_iter()
                    .find(|slot| slot.kind == SlotKind::Panel && !slot.children.is_empty())
                    .and_then(|slot| slot.edge)
            })
            .unwrap_or_else(inline_end_edge)
    }

    /// A window too small to dock a side panel: a URL aside opens in the
    /// compact aside browser over the main instead.
    pub fn aside_browser_is_compact(&self) -> bool {
        use lingxia_surface::SizeClass;
        !matches!(
            self.surface_derived_layout()
                .as_ref()
                .map(|layout| layout.size_class),
            Some(SizeClass::Regular)
        )
    }

    pub fn surface_derived_layout(&self) -> Option<lingxia_surface::LayoutPresentationPlan> {
        Some(window_controller(PRIMARY_WINDOW, &self.platform).presentation_plan())
    }

    /// Build an Adaptive Surface Layout node from the request's authoritative
    /// `role` (the core relationship) and `kind` (content/owner shaping).
    #[allow(clippy::too_many_arguments)]
    fn build_surface_node(
        &self,
        id: &str,
        content: SurfaceContentKind,
        position: SurfacePosition,
        path_or_url: &str,
        page_path: &Option<String>,
        owner: lingxia_surface::SurfaceOwner,
        role: lingxia_surface::Role,
        reuse_by_url: bool,
        interaction: lingxia_surface::SurfaceInteraction,
    ) -> lingxia_surface::Surface {
        use lingxia_surface::{
            Edge as LxEdge, FloatSpec, Placement, Role as LxRole, Surface as LxSurface,
            SurfaceContent as LxContent, SurfaceState as LxState,
        };
        // Edge only matters for a docked aside; a float popup is unanchored.
        let edge = if role == LxRole::Aside {
            match position {
                SurfacePosition::Left => Some(LxEdge::Left),
                SurfacePosition::Right => Some(LxEdge::Right),
                SurfacePosition::Top => Some(LxEdge::Top),
                SurfacePosition::Bottom => Some(LxEdge::Bottom),
                SurfacePosition::Center => None,
            }
        } else {
            None
        };
        let node_content = match content {
            SurfaceContentKind::Page => LxContent::Page {
                app_id: self.appid.clone(),
                path: page_path.clone().unwrap_or_else(|| path_or_url.to_string()),
            },
            SurfaceContentKind::Url => LxContent::Browser {
                initial_url: path_or_url.to_string(),
                reuse_by_url,
            },
        };
        LxSurface {
            id: id.to_string(),
            role,
            content: node_content,
            owner,
            placement: Placement {
                edge,
                preferred_size: None,
            },
            state: LxState::Mounted,
            float: (role == LxRole::Float).then(|| FloatSpec {
                dismiss: interaction.dismiss,
                modal: interaction.modal,
                close_button: interaction.close_button,
                ..FloatSpec::default()
            }),
        }
    }

    pub(crate) fn close_surfaces_for_owner(
        &self,
        owner_page_instance_id: &PageInstanceId,
        reason: CloseReason,
    ) {
        let close = |app: &LxApp| {
            let ids = app.surface_ids(|record| {
                record.owner_page_instance_id.as_deref() == Some(owner_page_instance_id.as_str())
            });
            app.close_surfaces(ids, reason);
        };
        close(self);
        // A page the host laid over the window owns what native code opens there for any lxapp.
        for other in surface_owners() {
            if other.appid != self.appid {
                close(&other);
            }
        }
    }

    /// Close any surfaces hosting the given page as their content.
    /// Used when a page-in-surface is disposed (e.g. SDK reclaim after a
    /// long hide) so the owner's `Surface` handle reliably receives an
    /// onClose event instead of being left holding a dead handle.
    pub(crate) fn close_surfaces_hosting(
        &self,
        content_page_instance_id: &PageInstanceId,
        reason: CloseReason,
    ) {
        let ids = self.surface_ids(|record| {
            record.content_page_instance_id.as_deref() == Some(content_page_instance_id.as_str())
        });
        self.close_surfaces(ids, reason);
    }

    /// Closes the pages Logic opened in surfaces, whose result nobody waits for once it restarted,
    /// and frees the slot of a plugin page still on its way. A page native code opened stays.
    pub(crate) fn close_pages_opened_by_logic(&self) {
        let ids = self.surface_ids(|record| {
            record.owner_page_instance_id.is_some() && record.content_page_instance_id.is_some()
        });
        self.close_surfaces(ids, CloseReason::OwnerClosed);
        self.active_plugin_flow
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take_if(|flow| flow.opening);
    }

    /// Unload every page held by a hidden surface. Each owner's handle closes
    /// with `reclaimed`.
    pub(crate) fn reclaim_hidden_surface_pages(&self) {
        let ids: Vec<String> = {
            let Ok(state) = self.state.lock() else {
                return;
            };
            let runtime = state.page_instance_runtime.lock().unwrap();
            state
                .surfaces
                .lock()
                .unwrap()
                .values()
                .filter_map(|record| record.content_page_instance_id.clone())
                .filter(|id| {
                    runtime.get(id).is_some_and(|record| {
                        record.lifecycle == crate::page::runtime::PageInstanceLifecycleState::Hidden
                    })
                })
                .collect()
        };
        for id in ids {
            if self.page_instance_is_retained(&id) {
                continue;
            }
            if let Err(err) = dispose_page_instance_by_id(&id, CloseReason::Reclaimed) {
                warn!("Failed to reclaim hidden surface page {}: {}", id, err)
                    .with_appid(self.appid.clone());
            }
        }
    }

    pub(crate) fn close_all_surfaces(&self, reason: CloseReason) {
        let ids = self.surface_ids(|_| true);
        self.close_surfaces(ids, reason);
    }

    /// Closes the windows native code waits for a callback in, which ends the wait.
    pub(crate) fn close_callback_windows(&self, reason: CloseReason) {
        let ids = self.surface_ids(|record| record.url_callback);
        self.close_surfaces(ids, reason);
    }

    fn surface_ids(&self, filter: impl Fn(&SurfaceRecord) -> bool) -> Vec<String> {
        self.state
            .lock()
            .ok()
            .map(|state| {
                state
                    .surfaces
                    .lock()
                    .unwrap()
                    .iter()
                    .filter_map(|(id, record)| filter(record).then_some(id.clone()))
                    .collect()
            })
            .unwrap_or_default()
    }

    fn close_surfaces(&self, ids: Vec<String>, reason: CloseReason) {
        let reason = close_reason_str(reason);
        for id in ids {
            #[cfg(all(test, feature = "js-appservice"))]
            if let Some(host) = crate::page::startup_test_host::for_app(&self.appid) {
                host.closed_surfaces
                    .lock()
                    .unwrap()
                    .push((id, reason.to_string()));
                continue;
            }
            if let Err(err) = self.close_surface(&id, reason) {
                warn!("Failed to close surface {}: {}", id, err).with_appid(self.appid.clone());
            }
        }
    }
}

/// Switcher rows show the registry name unless the user renamed that surface.
fn apply_registry_switcher_titles(
    mut snapshot: lingxia_surface::SurfaceSwitcherSnapshot,
) -> lingxia_surface::SurfaceSwitcherSnapshot {
    for item in &mut snapshot.items {
        if item.title_overridden {
            continue;
        }
        let app_id = match &item.content {
            lingxia_surface::SwitcherContentKind::Lxapp { app_id }
            | lingxia_surface::SwitcherContentKind::Page { app_id } => app_id.as_str(),
            _ => continue,
        };
        if let Some(name) = crate::lxapp_display_name(app_id) {
            item.title = Some(name);
        }
    }
    snapshot
}

/// An lxapp main's menu: its identity, Pin, its own MoreActions, then
/// restart and clean-cache; "Open in Side Panel" after the content; Uninstall
/// last, below every close. The home app is the root main: it neither pins,
/// moves, nor uninstalls.
fn lxapp_switcher_menu_parts(
    header: String,
    is_home: bool,
    pinned: bool,
    more_actions: Vec<lingxia_shell::SurfaceMenuItem>,
) -> lingxia_shell::SurfaceMenuParts {
    use lingxia_shell::{LxappSurfaceMenuAction as Action, SurfaceMenuItem as Item};
    let mut content = vec![vec![Item::information(header)]];
    if !is_home {
        content.push(vec![Item::lxapp(if pinned {
            Action::Unpin
        } else {
            Action::Pin
        })]);
    }
    content.push(more_actions);
    content.push(vec![
        Item::lxapp(Action::Restart),
        Item::lxapp(Action::CleanCacheRestart),
    ]);
    let mut parts = lingxia_shell::SurfaceMenuParts {
        content,
        close_app: true,
        ..Default::default()
    };
    if !is_home {
        parts.placement.push(Item::lxapp(Action::OpenInSide));
        let mut uninstall = Item::lxapp(Action::Uninstall);
        uninstall.role = lingxia_shell::SurfaceMenuItemRole::Destructive;
        parts.removal.push(uninstall);
    }
    parts
}

fn lxapp_surface_menu_header(
    app_id: &str,
    app_name: &str,
    version: &str,
    release_type: &str,
) -> String {
    let mut header = if app_name.trim().is_empty() {
        app_id.to_string()
    } else {
        app_name.trim().to_string()
    };
    if !version.trim().is_empty() {
        header.push_str(" · ");
        header.push_str(version.trim());
    }
    if release_type.trim().eq_ignore_ascii_case("draft") {
        header.push_str(" [DRAFT]");
    }
    header
}

fn validate_surface_interaction(
    kind: SurfaceKind,
    url_callback: bool,
    interaction: lingxia_surface::SurfaceInteraction,
) -> Result<(), lingxia_error::Error> {
    if kind == SurfaceKind::Window
        && interaction.dismiss == lingxia_surface::FloatDismiss::TapOutside
    {
        return Err(lingxia_error::Error::invalid_arg(
            "tapOutside dismissal requires an overlay surface",
        ));
    }
    if url_callback
        && interaction.dismiss == lingxia_surface::FloatDismiss::Manual
        && !interaction.close_button
    {
        return Err(lingxia_error::Error::invalid_arg(
            "a manual URL callback surface requires closeButton",
        ));
    }
    Ok(())
}

/// On a touch screen the way out of a drawer is a press beside it: room for one stays free, also
/// once the device is turned.
fn touch_drawer_width(width: f64, window: f64, screen: lingxia_platform::ScreenInfo) -> f64 {
    const FREE: f64 = 56.0;
    let narrowest = [window, screen.width, screen.height]
        .into_iter()
        .filter(|side| *side > 0.0)
        .fold(f64::INFINITY, f64::min);
    width.min((narrowest - FREE).max(1.0))
}

pub(crate) type SurfaceRecords = HashMap<String, SurfaceRecord>;

/// One strip height for every platform, published to the page as a chrome
/// inset. Mirrored by `LxAppSurface.fullChromeDragStripHeight` on macOS, which
/// cannot read a Rust constant.
pub(crate) fn full_chrome_drag_strip_height() -> f64 {
    WindowChrome::FULL_DRAG_STRIP_HEIGHT
}

/// Map a core-arbitrated role (+ resolved edge) back to the platform present
/// parameters, so native presentation follows the core's decision. A float keeps
/// its requested position (popup at that edge/center); an aside docks at its
/// edge; a main is a window.
fn present_params_for_role(
    role: lingxia_surface::Role,
    edge: Option<lingxia_surface::Edge>,
    requested_position: SurfacePosition,
) -> (SurfaceKind, SurfacePosition) {
    use lingxia_surface::{Edge as LxEdge, Role as LxRole};
    match role {
        LxRole::Main => (SurfaceKind::Window, SurfacePosition::Center),
        LxRole::Float => (SurfaceKind::Overlay, requested_position),
        LxRole::Aside => {
            let position = match edge {
                Some(LxEdge::Left) => SurfacePosition::Left,
                Some(LxEdge::Right) => SurfacePosition::Right,
                Some(LxEdge::Top) => SurfacePosition::Top,
                Some(LxEdge::Bottom) => SurfacePosition::Bottom,
                None => requested_position,
            };
            (SurfaceKind::Overlay, position)
        }
    }
}

fn surface_edge_name(edge: lingxia_surface::Edge) -> &'static str {
    match edge {
        lingxia_surface::Edge::Left => "left",
        lingxia_surface::Edge::Right => "right",
        lingxia_surface::Edge::Top => "top",
        lingxia_surface::Edge::Bottom => "bottom",
    }
}

fn parse_surface_edge(edge: &str) -> Result<lingxia_surface::Edge, lingxia_error::Error> {
    match edge.trim() {
        "left" => Ok(lingxia_surface::Edge::Left),
        "right" => Ok(lingxia_surface::Edge::Right),
        "top" => Ok(lingxia_surface::Edge::Top),
        "bottom" => Ok(lingxia_surface::Edge::Bottom),
        other => Err(lingxia_error::Error::invalid_arg(format!(
            "unknown surface edge: {other}"
        ))),
    }
}

fn surface_presentation(
    kind: SurfaceKind,
    role: lingxia_surface::Role,
    overlay: bool,
) -> &'static str {
    match (role, kind, overlay) {
        (lingxia_surface::Role::Main, _, _) => "main",
        (lingxia_surface::Role::Aside, _, true) => "overlay",
        (lingxia_surface::Role::Aside, _, false) => "dock",
        (lingxia_surface::Role::Float, _, _) => "popover",
    }
}

// A native plugin float can belong to an lxapp absent from the switcher.
fn surface_owners() -> impl Iterator<Item = Arc<LxApp>> {
    list_lxapps()
        .into_iter()
        .map(|info| info.appid)
        .chain(registered_plugin_owner_id().map(str::to_string))
        .filter_map(|appid| try_get(&appid))
}

fn surface_owner_appid(id: &str) -> Option<String> {
    surface_owners()
        .find(|owner| owner.has_surface(id))
        .map(|owner| owner.appid.clone())
}

/// The page the float `id` shows, as the owner of what opens over it.
#[cfg(feature = "webview")]
fn float_page_owner(id: &str) -> Option<lingxia_surface::SurfaceOwner> {
    let app_id = surface_owner_appid(id)?;
    let app = crate::lxapp::try_get(&app_id)?;
    let state = app.state.lock().ok()?;
    let surfaces = state.surfaces.lock().ok()?;
    let page_instance_id = surfaces.get(id)?.content_page_instance_id.clone()?;
    Some(lingxia_surface::SurfaceOwner::Page {
        app_id,
        page_instance_id,
    })
}

fn remove_surface_record_from_owner(id: &str, reason: &str) -> bool {
    surface_owner_appid(id)
        .and_then(|appid| crate::lxapp::try_get(&appid))
        .is_some_and(|owner| owner.remove_surface_record(id, reason))
}

/// A closed surface unloads its page at once; only `hide` keeps it. A page
/// that is also on its app's stack or pinned there outlives the surface.
fn dispose_surface_content(record: &SurfaceRecord, reason: &str) {
    // What a platform says of a surface whose view never came.
    #[cfg(feature = "webview")]
    if let ("failed" | "unavailable", Some(document)) = (reason, &record.document) {
        document.never_shown();
    }
    let Some(page_instance_id) = record.content_page_instance_id.as_deref() else {
        return;
    };
    let Some(page) = crate::lxapp::runtime_registry::find_page_by_instance_id(page_instance_id)
    else {
        return;
    };
    let Some(app) = crate::lxapp::try_get(&page.appid()) else {
        return;
    };
    if app.page_instance_is_retained(page_instance_id) {
        return;
    }
    let _ = dispose_page_instance_by_id(page_instance_id, CloseReason::from_reason_str(reason));
}

fn finite_or_nan(value: Option<f64>) -> f64 {
    match value {
        Some(value) if value.is_finite() => value,
        _ => f64::NAN,
    }
}

fn surface_content_str(content: SurfaceContentKind) -> &'static str {
    match content {
        SurfaceContentKind::Page => "page",
        SurfaceContentKind::Url => "url",
    }
}

fn surface_kind_str(kind: SurfaceKind) -> &'static str {
    match kind {
        SurfaceKind::Window => "window",
        SurfaceKind::Overlay => "overlay",
    }
}

fn surface_role_str(role: lingxia_surface::Role) -> &'static str {
    match role {
        lingxia_surface::Role::Main => "main",
        lingxia_surface::Role::Aside => "aside",
        lingxia_surface::Role::Float => "float",
    }
}

fn runtime_surface_info(appid: &str, id: &str, record: &SurfaceRecord) -> LxAppRuntimeSurfaceInfo {
    LxAppRuntimeSurfaceInfo {
        appid: appid.to_string(),
        id: id.to_string(),
        content: surface_content_str(record.content),
        target: record.target.clone(),
        owner_page_instance_id: record.owner_page_instance_id.clone(),
        content_page_instance_id: record.content_page_instance_id.clone(),
        kind: surface_kind_str(record.kind),
        role: surface_role_str(record.role),
        url_callback: record.url_callback,
        ephemeral_web_data: record.ephemeral_web_data,
    }
}

fn close_reason_str(reason: CloseReason) -> &'static str {
    match reason {
        CloseReason::User => "user",
        CloseReason::Programmatic => "programmatic",
        CloseReason::OwnerClosed => "owner_closed",
        CloseReason::AppClosed => "app_closed",
        CloseReason::Reclaimed => "reclaimed",
        CloseReason::Unknown => "unknown",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closing_a_browser_tab_opened_over_an_lxapp_main_selects_that_lxapp_again() {
        use lingxia_surface::{Role, Surface, SurfaceManager, SurfacePresentation};
        let mut manager = SurfaceManager::new(700.0);
        let home = Surface::lxapp("home", Role::Main, "home");
        let control = Surface::lxapp("control", Role::Main, "control");
        for main in [home, control] {
            let presentation = SurfacePresentation::for_content(&main.content);
            manager.open_main(main, presentation).unwrap();
        }
        assert_eq!(manager.graph().active_main_id.as_deref(), Some("control"));

        let tab = browser_main_surface("t1", "https://example.com/");
        let presentation = SurfacePresentation::for_content(&tab.content);
        let before = manager.switcher_snapshot().revision;
        manager.add_main(tab, presentation).unwrap();
        assert!(
            manager.switcher_snapshot().revision > before,
            "the switcher lists the tab"
        );
        assert_eq!(
            manager.graph().active_main_id.as_deref(),
            Some("control"),
            "opening never selects"
        );

        let id = browser_main_surface_id("t1");
        let before = manager.switcher_snapshot().revision;
        assert!(manager.set_active_main(&id));
        assert!(
            manager.switcher_snapshot().revision > before,
            "showing the tab is a real change"
        );

        let before = manager.switcher_snapshot().revision;
        assert!(matches!(
            manager.close(&id),
            lingxia_surface::CloseOutcome::Closed { .. }
        ));
        assert_eq!(manager.graph().active_main_id.as_deref(), Some("control"));
        assert!(
            manager.switcher_snapshot().revision > before,
            "the uncovered lxapp is a new layout, so it is mounted again"
        );
    }

    #[test]
    fn the_lxapp_a_desktop_window_shows_is_the_current_lxapp() {
        use lingxia_surface::{Role, Surface, SurfaceManager, SurfacePresentation};
        let root = tempfile::tempdir().unwrap();
        let platform = Platform::new(
            root.path().join("data").display().to_string(),
            root.path().join("cache").display().to_string(),
            "en-US".to_string(),
        )
        .unwrap();
        let (workers, _messages) =
            crate::appservice::LxAppWorkers::manual_for_test(std::time::Duration::from_secs(3));
        let lxapps = LxApps::new(platform, workers, 3);
        let run = uuid::Uuid::new_v4();
        let [home, web, gallery] = ["home", "web", "gallery"].map(|name| {
            let appid = format!("app.lingxia.shown.{name}.{run}");
            register_synthetic_lxapp(&appid);
            lxapps
                .ensure_lxapp(appid.clone(), Channel::Release)
                .unwrap();
            appid
        });
        let mut window = SurfaceManager::new(1200.0);
        for appid in [&home, &web, &gallery] {
            let main = Surface::lxapp(appid.as_str(), Role::Main, appid.as_str());
            let presentation = SurfacePresentation::for_content(&main.content);
            window.open_main(main, presentation).unwrap();
            lxapps.make_current(appid);
        }
        let follow = |window: &SurfaceManager| {
            let active = window.graph().active_main_id.clone().unwrap();
            let shown = lxapp_shown_by_main(window, &active).unwrap();
            assert!(lxapps.make_current(&shown));
            shown
        };

        // Reopening the root presents it without opening it again: the
        // window switches, and only the window says so.
        window.set_active_main(&home);
        assert_eq!(follow(&window), home);
        assert_eq!(lxapps.peek_lxapp_stack().as_deref(), Some(home.as_str()));

        // Closing the active main shows its neighbour in switcher order, not
        // the lxapp used before it.
        window.set_active_main(&gallery);
        follow(&window);
        assert!(matches!(
            window.close(&gallery),
            lingxia_surface::CloseOutcome::Closed { .. }
        ));
        lxapps.remove_from_stack(&gallery);
        assert_eq!(lxapps.peek_lxapp_stack().as_deref(), Some(home.as_str()));
        assert_eq!(follow(&window), web);
        assert_eq!(lxapps.peek_lxapp_stack().as_deref(), Some(web.as_str()));

        let tab = browser_main_surface("t1", "https://example.com/");
        let presentation = SurfacePresentation::for_content(&tab.content);
        window.add_main(tab, presentation).unwrap();
        assert_eq!(
            lxapp_shown_by_main(&window, &browser_main_surface_id("t1")),
            None,
            "a browser main leaves the current lxapp as it is"
        );
    }

    #[test]
    fn a_browser_tab_main_is_listed_once_and_leaves_with_its_tab() {
        use lingxia_surface::{Role, Surface, SurfaceManager, SurfacePresentation};
        let mut manager = SurfaceManager::new(700.0);
        let home = Surface::lxapp("home", Role::Main, "home");
        let presentation = SurfacePresentation::for_content(&home.content);
        manager.open_main(home, presentation).unwrap();
        for _ in 0..2 {
            let tab = browser_main_surface("t1", "https://example.com/");
            let presentation = SurfacePresentation::for_content(&tab.content);
            manager.add_main(tab, presentation).unwrap();
        }
        let id = browser_main_surface_id("t1");
        let listed = |manager: &SurfaceManager| {
            manager
                .switcher_snapshot()
                .items
                .iter()
                .filter(|item| item.surface_id == id)
                .count()
        };
        assert_eq!(listed(&manager), 1);
        manager.close(&id);
        assert_eq!(listed(&manager), 0);
        assert_eq!(manager.graph().active_main_id.as_deref(), Some("home"));
    }

    fn lxapp_slot(active: &str, collapsed: bool) -> lingxia_surface::PlanAsideSlot {
        lingxia_surface::PlanAsideSlot {
            kind: lingxia_surface::SlotKind::Panel,
            edge: None,
            children: vec!["agent".to_string(), "chat".to_string()],
            active_child: Some(active.to_string()),
            visible: true,
            overlay: false,
            collapsed,
            maximized: false,
        }
    }

    #[test]
    fn collapsing_the_lxapp_slot_hides_its_shown_child_and_restoring_shows_it() {
        let collapse = collapsed_lxapp_transition(None, Some(&lxapp_slot("agent", true)));
        assert_eq!(collapse.collapsed.as_deref(), Some("agent"));
        assert_eq!(collapse.hide.as_deref(), Some("agent"));
        assert_eq!(collapse.show, None);

        // Unrelated commits while collapsed owe nothing.
        let again = collapsed_lxapp_transition(Some("agent"), Some(&lxapp_slot("agent", true)));
        assert_eq!(
            again,
            CollapsedLxappTransition {
                collapsed: Some("agent".to_string()),
                ..Default::default()
            }
        );

        let restore = collapsed_lxapp_transition(Some("agent"), Some(&lxapp_slot("agent", false)));
        assert_eq!(
            restore,
            CollapsedLxappTransition {
                show: Some("agent".to_string()),
                ..Default::default()
            }
        );
    }

    #[test]
    fn a_restore_onto_another_child_or_a_closed_slot_shows_nothing() {
        // Opening "chat" restored the slot: chat's own presentation shows it.
        let switched = collapsed_lxapp_transition(Some("agent"), Some(&lxapp_slot("chat", false)));
        assert_eq!(switched, CollapsedLxappTransition::default());
        // The last child closed while collapsed.
        assert_eq!(
            collapsed_lxapp_transition(Some("agent"), None),
            CollapsedLxappTransition::default()
        );
    }

    #[test]
    fn views_are_sent_the_context_logic_describes() {
        // Logic's snapshot reports the revision counter as it reads the value,
        // so the test can see which came first.
        fn snapshot(appid: &str) -> Option<String> {
            (appid == "known").then(|| {
                let seen = VIEW_CONTEXT_REVISION.load(std::sync::atomic::Ordering::SeqCst);
                format!(r#"{{"sizeClass":"regular","width":900,"height":700,"canDock":false,"seen":{seen}}}"#)
            })
        }
        register_surface_context_snapshot(snapshot);
        let revision = |script: &str| -> u64 {
            script
                .rsplit(", ")
                .next()
                .unwrap()
                .trim_end_matches(");")
                .parse()
                .unwrap()
        };
        let seen = |script: &str| -> u64 {
            let start = script.find(r#""seen":"#).unwrap() + 7;
            script[start..].split('}').next().unwrap().parse().unwrap()
        };

        let script = view_surface_context_script("known").expect("a known lxapp has a context");
        assert!(
            script.starts_with(
                r#"var f = window.__lingxiaApplySurfaceContext; if (f) f({"sizeClass":"regular""#
            ),
            "{script}"
        );
        // The revision is taken before the value is read: a change landing in
        // between gets a later revision, so it can never be shadowed.
        assert!(revision(&script) <= seen(&script), "{script}");
        let next = view_surface_context_script_for("{}", next_surface_context_revision());
        assert!(revision(&next) > revision(&script), "{script} / {next}");

        // A new document is seeded before its bridge runtime runs.
        let seed = view_surface_context_seed("known").expect("a known lxapp is seeded");
        assert!(
            seed.starts_with("<script>") && seed.contains("surfaceContext:{"),
            "{seed}"
        );
        assert!(seed.contains("surfaceContextRevision:"), "{seed}");

        // An lxapp Logic cannot describe yet sends nothing.
        assert_eq!(view_surface_context_script("unknown"), None);
        assert_eq!(view_surface_context_seed("unknown"), None);
    }

    #[test]
    fn only_the_stable_lxapp_root_lacks_workspace_close_controls() {
        let home = lingxia_surface::Surface::lxapp("home", lingxia_surface::Role::Main, "home");
        let chat = lingxia_surface::Surface::lxapp("chat", lingxia_surface::Role::Main, "chat");
        let mut manager = lingxia_surface::SurfaceManager::new(1200.0);
        manager
            .open_main(home.clone(), lxapp_workspace_presentation(&home.content))
            .unwrap();
        manager
            .open_main(chat.clone(), lxapp_workspace_presentation(&chat.content))
            .unwrap();

        let snapshot = manager.switcher_snapshot();
        assert!(snapshot.items[0].root);
        assert!(!snapshot.items[0].closable);
        assert!(!snapshot.items[1].root);
        assert!(snapshot.items[1].closable);
        assert!(!snapshot.items[1].renameable);
    }

    #[test]
    fn a_promoted_lxapp_aside_is_a_closable_workspace_row() {
        let home = lingxia_surface::Surface::lxapp("home", lingxia_surface::Role::Main, "home");
        let mut manager = lingxia_surface::SurfaceManager::new(1200.0);
        manager
            .open_main(home.clone(), lxapp_workspace_presentation(&home.content))
            .unwrap();
        let mut chat =
            lingxia_surface::Surface::lxapp("chat", lingxia_surface::Role::Aside, "chat");
        chat.placement.edge = Some(lingxia_surface::Edge::Right);
        manager.open(chat.clone());

        assert!(manager.promote_aside_to_main("chat", lxapp_workspace_presentation(&chat.content)));

        let snapshot = manager.switcher_snapshot();
        assert_eq!(snapshot.items.len(), 2);
        assert_eq!(snapshot.items[1].surface_id, "chat");
        assert!(!snapshot.items[1].root);
        assert!(snapshot.items[1].closable);
        assert_eq!(snapshot.active_surface_id.as_deref(), Some("chat"));
    }

    #[test]
    fn main_visibility_publication_ignores_a_surface_migrated_to_aside() {
        let mut manager = lingxia_surface::SurfaceManager::new(1200.0);
        manager.open(lingxia_surface::Surface::lxapp(
            "home",
            lingxia_surface::Role::Main,
            "home",
        ));
        manager.open(lingxia_surface::Surface::native(
            "terminal",
            lingxia_surface::Role::Main,
            "terminal",
        ));
        manager.set_active_main("terminal");

        let mut terminal = manager.graph().get("terminal").unwrap().clone();
        terminal.role = lingxia_surface::Role::Aside;
        terminal.placement.edge = Some(lingxia_surface::Edge::Bottom);
        manager.open(terminal);
        let migrated = manager.presentation_plan();

        assert_eq!(migrated.active_main_id.as_deref(), Some("home"));
        assert_eq!(
            previous_main_for_visibility(&migrated, Some("terminal")),
            None
        );

        manager.open(lingxia_surface::Surface::native(
            "workspace",
            lingxia_surface::Role::Main,
            "terminal",
        ));
        let ordinary_switch = manager.presentation_plan();
        assert_eq!(
            previous_main_for_visibility(&ordinary_switch, Some("home")),
            Some("home")
        );
    }

    #[test]
    fn managed_operations_serialize_per_surface_identity() {
        let serializers = ManagedSurfaceSerializers::default();
        let first = serializers.lock_for("terminal", Some("project-a"));
        let guard = first.try_lock().expect("first caller acquires the lock");
        let same = serializers.lock_for("terminal", Some("project-a"));
        let other = serializers.lock_for("terminal", Some("project-b"));

        assert!(Arc::ptr_eq(&first, &same));
        assert!(same.try_lock().is_none());
        assert!(!Arc::ptr_eq(&first, &other));
        assert!(other.try_lock().is_some());

        drop(guard);
        assert!(same.try_lock().is_some());
    }

    #[test]
    fn page_surface_uses_the_exported_surface_role() {
        let surface = PageSurface {
            id: "settings".to_string(),
            page_path: None,
            page_instance_id: None,
            kind: SurfaceKind::Window,
            role: crate::SurfaceRole::Main,
            position: SurfacePosition::Center,
            presentation: "window".to_string(),
            chrome: WindowChrome::System,
        };
        let role: crate::SurfaceRole = surface.role;
        assert_eq!(role, crate::SurfaceRole::Main);
    }

    #[test]
    fn managed_provider_preserves_native_instance_identity() {
        let native = lingxia_surface::Surface::native_instance(
            "native:terminal:1",
            lingxia_surface::Role::Main,
            "terminal",
            Some("project-a".to_string()),
        );
        assert_eq!(
            managed_provider_for_surface(&native),
            ManagedSurfaceProvider::Native {
                capability: "terminal".to_string(),
                instance_key: Some("project-a".to_string()),
            }
        );

        let lxapp = lingxia_surface::Surface::lxapp(
            "lingxia-chat",
            lingxia_surface::Role::Aside,
            "lingxia-chat",
        );
        assert_eq!(
            managed_provider_for_surface(&lxapp),
            ManagedSurfaceProvider::Declared
        );
    }

    #[test]
    fn lxapp_surface_menu_header_includes_channel_badge() {
        assert_eq!(
            lxapp_surface_menu_header("demo", "Showcase", "1.2.3", "draft"),
            "Showcase · 1.2.3 [DRAFT]"
        );
        assert_eq!(lxapp_surface_menu_header("demo", "", "", "release"), "demo");
    }

    #[test]
    fn switcher_menu_moves_pins_and_uninstalls_only_guest_lxapps() {
        use lingxia_shell::{LxappSurfaceMenuAction as Action, SurfaceMenuAction};
        let has = |parts: &lingxia_shell::SurfaceMenuParts, wanted: Action| {
            parts
                .content
                .iter()
                .flatten()
                .chain(&parts.placement)
                .chain(&parts.removal)
                .any(|item| item.action == SurfaceMenuAction::Lxapp { action: wanted })
        };

        let home = lxapp_switcher_menu_parts("Home".into(), true, false, Vec::new());
        assert!(has(&home, Action::Restart));
        for absent in [
            Action::Pin,
            Action::Unpin,
            Action::OpenInSide,
            Action::Uninstall,
        ] {
            assert!(!has(&home, absent));
        }

        let guest = lxapp_switcher_menu_parts("Guest".into(), false, true, Vec::new());
        assert!(has(&guest, Action::Unpin) && !has(&guest, Action::Pin));
        assert_eq!(
            guest.placement[0].action,
            SurfaceMenuAction::Lxapp {
                action: Action::OpenInSide
            }
        );
        assert_eq!(
            guest.removal[0].action,
            SurfaceMenuAction::Lxapp {
                action: Action::Uninstall
            }
        );
        assert_eq!(
            guest.removal[0].role,
            lingxia_shell::SurfaceMenuItemRole::Destructive
        );
    }

    #[test]
    fn keyed_native_instance_keeps_identity_separate_from_requested_role() {
        let surface = host_aside_node(
            "terminal",
            lingxia_surface::SurfaceContent::Native {
                capability: "terminal".into(),
                instance_key: None,
            },
            "bottom",
        );
        let declaration = NativeSurfaceDeclaration {
            presentation: lingxia_surface::SurfacePresentation::for_content(&surface.content),
            surface,
            declared_edge: Some("bottom".to_string()),
        };

        let (default_surface, _) =
            instantiate_native_declaration(declaration.clone(), "terminal", None, None, None, None);
        assert_eq!(default_surface.role, lingxia_surface::Role::Aside);
        assert_eq!(
            default_surface.placement.edge,
            Some(lingxia_surface::Edge::Bottom)
        );

        let (workspace, presentation) = instantiate_native_declaration(
            declaration,
            "terminal",
            Some("project-a"),
            Some(7),
            Some(SurfaceRole::Main),
            None,
        );
        assert_eq!(workspace.id, "native:terminal:7");
        assert_eq!(workspace.role, lingxia_surface::Role::Main);
        assert_eq!(workspace.placement.edge, None);
        assert_eq!(
            workspace.content.native_identity(),
            Some(("terminal", Some("project-a")))
        );
        assert!(presentation.capabilities.close);
        assert!(presentation.capabilities.rename);
        assert_eq!(presentation.automatic_title.as_deref(), Some("Terminal"));
    }

    fn url_record(url_callback: bool, ephemeral_web_data: bool) -> SurfaceRecord {
        SurfaceRecord {
            chrome: WindowChrome::System,
            owner_page_instance_id: Some("owner".to_string()),
            content_page_instance_id: None,
            content: SurfaceContentKind::Url,
            target: "https://example.com/login".to_string(),
            kind: SurfaceKind::Overlay,
            role: lingxia_surface::Role::Aside,
            covers_window: false,
            url_callback,
            ephemeral_web_data,
            #[cfg(feature = "webview")]
            document: None,
        }
    }

    #[test]
    fn automation_surface_inventory_distinguishes_url_callbacks() {
        let regular = runtime_surface_info("demo", "web", &url_record(false, false));
        assert_eq!(regular.content, "url");
        assert!(!regular.url_callback);
        assert!(!regular.ephemeral_web_data);

        let callback = runtime_surface_info("demo", "login", &url_record(true, true));
        assert_eq!(callback.target, "https://example.com/login");
        assert!(callback.url_callback);
        assert!(callback.ephemeral_web_data);
    }

    #[test]
    fn url_callback_manual_dismissal_requires_native_close_button() {
        let invalid = lingxia_surface::SurfaceInteraction {
            close_button: false,
            dismiss: lingxia_surface::FloatDismiss::Manual,
            modal: true,
        };
        assert!(validate_surface_interaction(SurfaceKind::Overlay, true, invalid).is_err());

        assert!(
            validate_surface_interaction(
                SurfaceKind::Overlay,
                true,
                lingxia_surface::SurfaceInteraction::url_callback(),
            )
            .is_ok()
        );
    }

    #[test]
    fn a_drawer_on_a_touch_screen_leaves_room_to_press_beside_it() {
        let screen = |width, height| lingxia_platform::ScreenInfo {
            width,
            height,
            scale: 3.0,
        };
        for (asked, window, screen, width, what) in [
            (420.0, 390.0, screen(390.0, 844.0), 334.0, "a phone"),
            (
                420.0,
                844.0,
                screen(844.0, 390.0),
                334.0,
                "it may be turned",
            ),
            (320.0, 390.0, screen(390.0, 844.0), 320.0, "it fits"),
            (420.0, 1180.0, screen(1180.0, 820.0), 420.0, "a tablet"),
            (420.0, 375.0, screen(1180.0, 820.0), 319.0, "a third of one"),
            (420.0, 390.0, screen(0.0, 0.0), 334.0, "no screen known"),
        ] {
            assert_eq!(touch_drawer_width(asked, window, screen), width, "{what}");
        }
    }

    #[test]
    fn window_rejects_tap_outside_dismissal() {
        assert!(
            validate_surface_interaction(
                SurfaceKind::Window,
                false,
                lingxia_surface::SurfaceInteraction::standard(),
            )
            .is_err()
        );
        assert!(
            validate_surface_interaction(
                SurfaceKind::Window,
                false,
                lingxia_surface::SurfaceInteraction::window(),
            )
            .is_ok()
        );
    }

    #[test]
    fn host_aside_keeps_surface_identity_separate_from_native_content() {
        let surface = host_aside_node(
            "shell:terminal",
            lingxia_surface::SurfaceContent::Native {
                capability: "terminal".into(),
                instance_key: None,
            },
            "bottom",
        );

        assert_eq!(surface.id, "shell:terminal");
        assert_eq!(
            surface.content.slot_kind(),
            lingxia_surface::SlotKind::Native
        );
        assert_eq!(surface.placement.edge, Some(lingxia_surface::Edge::Bottom));
    }

    fn switcher_intent(
        revision: u64,
        surface_id: &str,
        action: lingxia_shell::SurfaceMenuBuiltinAction,
    ) -> lingxia_shell::SurfaceMenuIntent {
        lingxia_shell::SurfaceMenuIntent {
            revision,
            surface_id: surface_id.into(),
            action: lingxia_shell::SurfaceMenuAction::Switcher { action },
            value: None,
        }
    }

    #[test]
    fn a_programmatic_close_forgets_the_apps_window_surface() {
        let _host = crate::headless_views();
        let root = tempfile::tempdir().unwrap();
        let platform = Arc::new(
            Platform::new(
                root.path().join("data").display().to_string(),
                root.path().join("cache").display().to_string(),
                "en-US".to_string(),
            )
            .unwrap(),
        );
        let appid = format!("app.lingxia.close-forgets.{}", uuid::Uuid::new_v4());
        register_synthetic_lxapp(&appid);
        let app = Arc::new(
            LxApp::new_with_session_class_for_test(
                appid.clone(),
                platform.clone(),
                crate::appservice::LxAppWorkers::init(1).unwrap(),
                AppSessionClass::StandardApp,
            )
            .unwrap(),
        );
        let controller = window_controller(PRIMARY_WINDOW, &platform);
        {
            let mut manager = controller.manager.lock().unwrap();
            let home = format!("{appid}.home");
            manager.open(lingxia_surface::Surface::lxapp(
                home.as_str(),
                lingxia_surface::Role::Main,
                home.as_str(),
            ));
            manager.open(lingxia_surface::Surface::lxapp(
                appid.as_str(),
                lingxia_surface::Role::Main,
                appid.as_str(),
            ));
        }

        let removed = app.close_window_surfaces(CloseReason::Programmatic);

        assert_eq!(removed, [appid.as_str()]);
        assert!(
            controller
                .manager
                .lock()
                .unwrap()
                .graph()
                .get(&appid)
                .is_none()
        );
    }

    #[test]
    fn surface_menu_transaction_rejects_root_close() {
        let mut manager = lingxia_surface::SurfaceManager::new(1200.0);
        manager.open(lingxia_surface::Surface::native(
            "terminal",
            lingxia_surface::Role::Main,
            "terminal",
        ));
        manager.open(lingxia_surface::Surface::browser(
            "browser",
            lingxia_surface::Role::Main,
            "https://example.com",
        ));
        let before = manager.switcher_snapshot();

        let execution = execute_surface_menu_intent(
            &mut manager,
            switcher_intent(
                before.revision,
                "terminal",
                lingxia_shell::SurfaceMenuBuiltinAction::Close,
            ),
        );

        assert!(!execution.accepted);
        assert!(execution.removed_surface_ids.is_empty());
        assert_eq!(execution.snapshot, before);
    }

    #[test]
    fn surface_menu_transaction_closes_non_root_atomically() {
        let mut manager = lingxia_surface::SurfaceManager::new(1200.0);
        manager.open(lingxia_surface::Surface::native(
            "terminal",
            lingxia_surface::Role::Main,
            "terminal",
        ));
        manager.open(lingxia_surface::Surface::browser(
            "browser",
            lingxia_surface::Role::Main,
            "https://example.com",
        ));
        let revision = manager.switcher_snapshot().revision;

        let execution = execute_surface_menu_intent(
            &mut manager,
            switcher_intent(
                revision,
                "browser",
                lingxia_shell::SurfaceMenuBuiltinAction::Close,
            ),
        );

        assert!(execution.accepted);
        assert_eq!(execution.removed_surface_ids, ["browser"]);
        assert_eq!(
            execution.snapshot.root_surface_id.as_deref(),
            Some("terminal")
        );
        assert_eq!(execution.snapshot.items.len(), 1);
    }

    #[test]
    fn surface_menu_transaction_rejects_stale_revision() {
        let mut manager = lingxia_surface::SurfaceManager::new(1200.0);
        manager.open(lingxia_surface::Surface::native(
            "terminal",
            lingxia_surface::Role::Main,
            "terminal",
        ));
        manager.open(lingxia_surface::Surface::browser(
            "browser",
            lingxia_surface::Role::Main,
            "https://example.com",
        ));
        let stale_revision = manager.switcher_snapshot().revision;
        assert!(manager.update_automatic_title("browser", Some("Example")));

        let execution = execute_surface_menu_intent(
            &mut manager,
            switcher_intent(
                stale_revision,
                "browser",
                lingxia_shell::SurfaceMenuBuiltinAction::Close,
            ),
        );

        assert!(!execution.accepted);
        assert!(manager.graph().get("browser").is_some());
    }
}
