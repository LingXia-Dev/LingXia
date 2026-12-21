//! Platform-neutral semantic core for the LingXia host shell.
//!
//! This crate owns app-declared sidebar actions, user-owned Pins, validation,
//! Pin persistence, and deterministic state transitions. It deliberately
//! has no dependency on lxapps, the surface graph, browser bookmarks, Logic,
//! or platform UI. Host integration resolves metadata and executes activation;
//! platform skins only render resolved snapshots and report stable ids.

mod error;
mod manager;
mod pin;
mod runtime;
mod sidebar_action;
mod sidebar_chrome;
mod store;
mod surface_menu;

pub use error::{ShellError, ShellResult};
pub use manager::{ShellManager, ShellSnapshot};
pub use pin::{
    MAX_SHELL_PINS, PinCollection, PinMutation, ShellPin, ShellPinTarget, normalize_site_url,
};
pub use runtime::{
    ShellHost, SidebarActionIntent, activate_sidebar_action, add_pins_change_listener,
    apply_current_pins, apply_current_sidebar_actions, initialize, is_pinned, is_site_url_pinned,
    manager, pin_site, pins, reorder_pins, resolved_sidebar_actions, set_pinned,
    set_sidebar_chrome, set_window_frame, sidebar_chrome, site_pin_for_id, site_pin_for_url,
    unpin_site_id, unpin_site_url, update_site_pin, window_frame,
};
pub use sidebar_action::{
    MAX_HEADER_SIDEBAR_ACTIONS, MAX_SIDEBAR_ACTION_VALUES, ResolvedShellSidebarAction,
    ShellSidebarAction, ShellSidebarActionUpdate, SidebarActionCollection, SidebarActionPlacement,
};
pub use sidebar_chrome::{
    DEFAULT_EXPANDED_SIDEBAR_WIDTH, DEFAULT_MAIN_WINDOW_SIZE, MIN_MAIN_WINDOW_SIZE,
    ShellWindowState, SidebarChrome, WindowFrame, initial_main_window_size,
};
pub use store::{PIN_STORE_FILE, SHELL_WINDOW_FILE, ShellStore};
pub use surface_menu::{
    BrowserSurfaceMenuAction, LxappSurfaceMenuAction, MainRow, SurfaceMenuAction,
    SurfaceMenuBuiltinAction, SurfaceMenuContext, SurfaceMenuIntent, SurfaceMenuItem,
    SurfaceMenuItemRole, SurfaceMenuParts, SurfaceMenuSection, SurfaceMenuSectionKind,
    SurfaceMenuSnapshot, compose_surface_menu, compose_surface_menu_parts, main_rows_close_targets,
};
