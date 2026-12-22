//! Window management. A window id is a `CGWindowID`. This process's own windows
//! are driven through AppKit and need no grant. Another app's window is mapped to
//! its AX window by matching position and size, then driven through
//! `AXPosition`/`AXSize`/`AXMinimized`/`AXRaise`/close-button, which needs the
//! Accessibility permission.

use super::axui::{AxEl, require_trusted};
use super::own;
use super::{display_for_rect, displays, parse_window_id};
use crate::error::{Error, Result};
use crate::model::{Rect, Window, WindowTarget};

/// Resolve a target to its current `CGWindow` record.
fn resolve(target: &WindowTarget) -> Result<Window> {
    match target {
        WindowTarget::Id(id) => {
            let wid = parse_window_id(id)?;
            super::window_record(wid)?
                .ok_or_else(|| Error::Stale(format!("window {id} no longer exists")))
        }
        WindowTarget::Match(query) => {
            let mut wins = super::windows(query)?;
            match wins.len() {
                0 => Err(Error::NotFound("no window matched the query".into())),
                1 => Ok(wins.remove(0)),
                n => Err(Error::Ambiguous(format!(
                    "{n} windows matched; refine --match or use --window <id>"
                ))),
            }
        }
    }
}

/// Map a `CGWindowID` string to its AX window element by matching geometry
/// within the owning application.
pub(super) fn ax_window_for_id(window_id: &str) -> Result<AxEl> {
    let wid = parse_window_id(window_id)?;
    let target = super::window_record(wid)?
        .ok_or_else(|| Error::Stale(format!("window {window_id} no longer exists")))?;
    // AX answers a query about this process's own elements in process, ungated.
    if !own::is_own(target.pid) {
        require_trusted()?;
    }
    let app = AxEl::for_app(target.pid as i32)?;
    let ax_windows = app.windows();
    // Accessibility has no public bridge from an AX window to its CGWindowID,
    // so match geometry within the owning app.
    let window_count = ax_windows.len();
    let mut readable = 0usize;
    let mut best: Option<(f64, AxEl)> = None;
    for w in ax_windows {
        let (Some(pos), Some(size)) = (w.attr_point("AXPosition"), w.attr_size("AXSize")) else {
            continue;
        };
        readable += 1;
        let dx = pos.x - target.bounds.x as f64;
        let dy = pos.y - target.bounds.y as f64;
        let dw = size.width - target.bounds.w as f64;
        let dh = size.height - target.bounds.h as f64;
        let score = dx * dx + dy * dy + dw * dw + dh * dh;
        if best.as_ref().is_none_or(|(s, _)| score < *s) {
            best = Some((score, w));
        }
    }
    if let Some((_, w)) = best {
        return Ok(w);
    }
    // No window's geometry answered. That is an
    // accessibility failure, not a stale window id: `AXIsProcessTrusted` keeps
    // answering yes after macOS invalidates the grant — which rebuilding an
    // unsigned app does — and every attribute read then comes back empty.
    if readable == 0 {
        return Err(Error::Permission(format!(
            "process {pid} exposed {window_count} accessibility window(s) but no readable geometry, \
             so window {window_id} cannot be resolved. Re-grant Accessibility to {app} in System \
             Settings › Privacy & Security; macOS drops the grant when the binary changes while \
             still reporting the process as trusted.",
            pid = target.pid,
            app = crate::responsible_app()
        )));
    }
    Err(Error::NotFound(format!(
        "no AX window matched {window_id} among {readable} positioned window(s) of process {}",
        target.pid
    )))
}

/// Update a snapshot's geometry from the AX element, which reflects a
/// position/size change immediately — unlike CGWindowList, whose compositor
/// snapshot lags a move/resize by a frame or two.
fn with_ax_geometry(ax: &AxEl, mut w: Window) -> Window {
    if let Some(p) = ax.attr_point("AXPosition") {
        w.bounds.x = p.x.round() as i32;
        w.bounds.y = p.y.round() as i32;
    }
    if let Some(s) = ax.attr_size("AXSize") {
        w.bounds.w = s.width.round() as i32;
        w.bounds.h = s.height.round() as i32;
    }
    w
}

pub fn status(target: &WindowTarget) -> Result<Window> {
    resolve(target)
}

pub fn focus(target: &WindowTarget) -> Result<Window> {
    use objc2_app_kit::{NSApplicationActivationOptions, NSRunningApplication};
    let w = resolve(target)?;
    if own::is_own(w.pid) {
        return own::focus(&w);
    }
    require_trusted()?;
    // Activate the owning app: setting AXFrontmost alone does not steal the
    // foreground from another process, so keyboard input would go elsewhere.
    if let Some(app) =
        NSRunningApplication::runningApplicationWithProcessIdentifier(w.pid as libc::pid_t)
    {
        app.activateWithOptions(NSApplicationActivationOptions::ActivateAllWindows);
    }
    // Also set app-level frontmost via AX for apps that honor it, then raise
    // this specific window and make it the main one.
    let _ = AxEl::for_app(w.pid as i32)?.set_bool("AXFrontmost", true);
    let ax = ax_window_for_id(&w.id)?;
    let _ = ax.perform("AXRaise");
    let _ = ax.set_bool("AXMain", true);
    Ok(with_ax_geometry(&ax, w))
}

pub fn activate(target: &WindowTarget) -> Result<Window> {
    focus(target)
}

pub fn raise(target: &WindowTarget) -> Result<Window> {
    let w = resolve(target)?;
    if own::is_own(w.pid) {
        return own::raise(&w);
    }
    let ax = ax_window_for_id(&w.id)?;
    // Best-effort: some windows (e.g. Calculator's fixed panel) don't expose the
    // AXRaise action. Treat "unsupported" as a no-op rather than a hard failure.
    let _ = ax.perform("AXRaise");
    Ok(with_ax_geometry(&ax, w))
}

pub fn move_to(target: &WindowTarget, x: i32, y: i32) -> Result<Window> {
    let w = resolve(target)?;
    if own::is_own(w.pid) {
        let rect = Rect { x, y, ..w.bounds };
        return own::set_frame(&w, rect);
    }
    let ax = ax_window_for_id(&w.id)?;
    ax.set_point("AXPosition", x as f64, y as f64)?;
    Ok(with_ax_geometry(&ax, w))
}

pub fn move_to_display(target: &WindowTarget, display_id: &str) -> Result<Window> {
    let w = resolve(target)?;
    let ds = displays()?;
    let d = ds
        .iter()
        .find(|d| d.id == display_id)
        .ok_or_else(|| Error::NotFound(format!("no display {display_id}")))?;
    if own::is_own(w.pid) {
        let rect = Rect {
            x: d.work_area.x,
            y: d.work_area.y,
            ..w.bounds
        };
        return own::set_frame(&w, rect);
    }
    let ax = ax_window_for_id(&w.id)?;
    ax.set_point("AXPosition", d.work_area.x as f64, d.work_area.y as f64)?;
    Ok(with_ax_geometry(&ax, w))
}

pub fn resize(target: &WindowTarget, width: i32, height: i32) -> Result<Window> {
    if width <= 0 || height <= 0 {
        return Err(Error::Usage("width/height must be positive".into()));
    }
    let w = resolve(target)?;
    if own::is_own(w.pid) {
        // AXSize keeps the top-left corner; so does this.
        let rect = Rect {
            w: width,
            h: height,
            ..w.bounds
        };
        return own::set_frame(&w, rect);
    }
    let ax = ax_window_for_id(&w.id)?;
    ax.set_size("AXSize", width as f64, height as f64)?;
    Ok(with_ax_geometry(&ax, w))
}

pub fn minimize(target: &WindowTarget) -> Result<Window> {
    let w = resolve(target)?;
    if own::is_own(w.pid) {
        own::minimize(&w)?;
    } else {
        ax_window_for_id(&w.id)?.set_bool("AXMinimized", true)?;
    }
    // A minimized window leaves the on-screen list, so re-querying would either
    // miss it or (mid-animation) still report it as non-minimized. Report the
    // state we just set directly.
    Ok(Window {
        minimized: true,
        visible: false,
        ..w
    })
}

pub fn restore(target: &WindowTarget) -> Result<Window> {
    let w = resolve(target)?;
    if own::is_own(w.pid) {
        return own::restore(&w);
    }
    let ax = ax_window_for_id(&w.id)?;
    ax.set_bool("AXMinimized", false)?;
    Ok(with_ax_geometry(&ax, w))
}

/// macOS has no true "maximize"; approximate it by filling the window's display
/// work area (best-effort; the app may clamp to its own min/max size).
pub fn maximize(target: &WindowTarget) -> Result<Window> {
    let w = resolve(target)?;
    let ds = displays()?;
    let (id, ..) = display_for_rect(&ds, &w.bounds);
    let d = ds
        .iter()
        .find(|d| d.id == id)
        .or_else(|| ds.first())
        .ok_or_else(|| Error::Unavailable("no display for window".into()))?;
    if own::is_own(w.pid) {
        return own::set_frame(&w, d.work_area);
    }
    let ax = ax_window_for_id(&w.id)?;
    ax.set_bool("AXMinimized", false)?;
    ax.set_point("AXPosition", d.work_area.x as f64, d.work_area.y as f64)?;
    ax.set_size("AXSize", d.work_area.w as f64, d.work_area.h as f64)?;
    Ok(with_ax_geometry(&ax, w))
}

/// AX cannot set another app's window level, so always-on-top is unsupported.
pub fn set_always_on_top(_target: &WindowTarget, _on: bool) -> Result<Window> {
    Err(Error::Unsupported(
        "always-on-top is not settable through the macOS Accessibility API".into(),
    ))
}

/// Ask a window to close as its close button does. Destructive.
pub fn close(target: &WindowTarget) -> Result<Window> {
    let w = resolve(target)?;
    if own::is_own(w.pid) {
        own::close(&w)?;
        return Ok(w);
    }
    let ax = ax_window_for_id(&w.id)?;
    let button = ax
        .attr_element("AXCloseButton")
        .ok_or_else(|| Error::Unsupported("window has no close button".into()))?;
    button.perform("AXPress")?;
    // Report the pre-close snapshot; the window is likely gone by now.
    Ok(w)
}
