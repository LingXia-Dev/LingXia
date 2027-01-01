//! A window overlay: a see-through page in a borderless popup owned by a host window, covering
//! it and following it. Its swap chain composes with premultiplied alpha over whatever is below;
//! a child window over a page's swap chain could not blend. Everything runs on the thread that
//! made the overlay, which must pump messages.
use crate::{Page, Scheme, Shell, view};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use std::sync::{Arc, Mutex, MutexGuard};
#[cfg(feature = "gpu")]
use windows::Win32::Foundation::COLORREF;
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Dwm::{
    DWM_WINDOW_CORNER_PREFERENCE, DWMWA_EXTENDED_FRAME_BOUNDS, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWMWCP_DEFAULT, DWMWCP_ROUND, DWMWCP_ROUNDSMALL, DwmGetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    CHILDID_SELF, EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE, EVENT_OBJECT_LOCATIONCHANGE,
    EVENT_OBJECT_SHOW, GA_ROOT, GWL_EXSTYLE, GWL_STYLE, GetAncestor, GetForegroundWindow,
    GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId, HWND_TOP, IsChild, IsWindow,
    IsWindowVisible, IsZoomed, OBJID_WINDOW, SW_HIDE, SW_SHOWNOACTIVATE, SWP_FRAMECHANGED,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetForegroundWindow, SetWindowLongPtrW, SetWindowPos,
    ShowWindow, WINEVENT_OUTOFCONTEXT, WS_CAPTION, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT, WS_THICKFRAME,
};
#[cfg(feature = "gpu")]
use windows::Win32::UI::WindowsAndMessaging::{
    LWA_ALPHA, SetLayeredWindowAttributes, WS_EX_NOREDIRECTIONBITMAP,
};

/// The visible top-level window holding `hwnd`.
pub fn root_window(hwnd: isize) -> Option<isize> {
    // SAFETY: plain queries on a window handle that may be stale.
    unsafe {
        let root = GetAncestor(HWND(hwnd as *mut _), GA_ROOT);
        (IsWindow(Some(root)).as_bool() && IsWindowVisible(root).as_bool())
            .then_some(root.0 as isize)
    }
}

/// The foreground window when it is this process's.
pub fn active_window() -> Option<isize> {
    // SAFETY: plain queries.
    unsafe {
        let window = GetForegroundWindow();
        let mut process = 0;
        GetWindowThreadProcessId(window, Some(&mut process as *mut u32));
        (!window.is_invalid() && process == GetCurrentProcessId()).then_some(window.0 as isize)
    }
}

struct Owned {
    /// The owner window, which may hold more than one overlay (feedback and a media preview).
    owner: isize,
    /// The hook this overlay set on its owner: each overlay hears only its own.
    hook: isize,
    page: Weak<Page>,
    region: Region,
    closed: Rc<dyn Fn()>,
    hidden: bool,
}

/// Overlay windows, each with the window of the page its glass looks at. Those pages are on other
/// threads than the overlays.
static LOOKING: Mutex<Vec<(isize, isize)>> = Mutex::new(Vec::new());

fn looking() -> MutexGuard<'static, Vec<(isize, isize)>> {
    LOOKING.lock().unwrap_or_else(|p| p.into_inner())
}

thread_local! {
    /// Overlays on this thread by their own window, for their owner's move and close events.
    static OWNED: RefCell<HashMap<isize, Owned>> = RefCell::new(HashMap::new());
}

pub struct Overlay {
    page: Rc<Page>,
    owner: isize,
    hook: HWINEVENTHOOK,
}

impl Overlay {
    /// A hidden-until-drawn overlay over `owner`, passing input through and without focus.
    /// `closed` runs on this thread when `owner` goes or the overlay finds it cannot draw.
    pub fn new(
        token: i64,
        shell: Arc<dyn Shell>,
        worker: &str,
        owner: isize,
        region: Region,
        closed: Box<dyn Fn()>,
    ) -> Result<Self, String> {
        let (bounds, radii) = cover(owner, region);
        let base_style = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        #[cfg(feature = "gpu")]
        let use_dcomp = !crate::is_cpu_fallback();
        #[cfg(feature = "gpu")]
        let ex_style = if use_dcomp {
            base_style | WS_EX_NOREDIRECTIONBITMAP
        } else {
            base_style
        };
        #[cfg(not(feature = "gpu"))]
        let ex_style = base_style;
        let page = Page::with_window(
            token,
            shell,
            worker,
            true,
            Scheme::Auto,
            bounds,
            true,
            || {
                let popup = view::create_popup(owner, ex_style)?;
                // SAFETY: the new window of this thread; a DirectComposition layered window needs its
                // alpha set before it shows, whereas CPU overlays present via `UpdateLayeredWindow`.
                #[cfg(feature = "gpu")]
                if use_dcomp {
                    let _ = unsafe {
                        SetLayeredWindowAttributes(
                            HWND(popup as *mut _),
                            COLORREF(0),
                            255,
                            LWA_ALPHA,
                        )
                    };
                }
                Ok(popup)
            },
        )?;
        let [left, top, width, height] = bounds;
        page.set_bounds(left, top, width, height, radii);
        let mut process = 0;
        // SAFETY: an out-parameter; the hook calls back on this thread's message loop.
        let hook = unsafe {
            let thread =
                GetWindowThreadProcessId(HWND(owner as *mut _), Some(&mut process as *mut u32));
            SetWinEventHook(
                EVENT_OBJECT_DESTROY,
                EVENT_OBJECT_LOCATIONCHANGE,
                None,
                Some(owner_event),
                process,
                thread,
                WINEVENT_OUTOFCONTEXT,
            )
        };
        OWNED.with(|owned| {
            owned.borrow_mut().insert(
                page.hwnd(),
                Owned {
                    owner,
                    hook: hook.0 as isize,
                    page: Rc::downgrade(&page),
                    region,
                    closed: Rc::from(closed),
                    hidden: false,
                },
            )
        });
        Ok(Self { page, owner, hook })
    }

    pub fn page(&self) -> &Page {
        &self.page
    }

    /// Blocking, the overlay takes every click over the owner; otherwise all pass through.
    pub fn block(&self, block: bool) {
        let window = self.window();
        // SAFETY: this thread's window; the frame change applies the new style.
        unsafe {
            let style = GetWindowLongPtrW(window, GWL_EXSTYLE);
            let transparent = WS_EX_TRANSPARENT.0 as isize;
            let style = if block {
                style & !transparent
            } else {
                style | transparent
            };
            SetWindowLongPtrW(window, GWL_EXSTYLE, style);
            let _ = SetWindowPos(
                window,
                Some(HWND_TOP),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        }
        if block {
            crate::layered::block(self.page.hwnd());
        }
    }

    /// The overlay's glass looks at page `token`, wherever that lies on it.
    pub fn look_at(&self, token: Option<i64>) {
        let page = token.and_then(crate::window_of);
        {
            let mut looking = looking();
            looking.retain(|(overlay, _)| *overlay != self.page.hwnd());
            looking.extend(page.map(|page| (self.page.hwnd(), page)));
        }
        place(&self.page);
    }

    /// Focused, the overlay takes the keyboard; unfocused, the owner gets it back.
    pub fn focus(&self, focused: bool) {
        let window = self.window();
        // SAFETY: this thread's window and its owner.
        unsafe {
            if focused {
                // Not over a page that cannot be reached or seen itself.
                if self.page.within_reach() {
                    let _ = SetForegroundWindow(window);
                }
                self.page.focus();
            } else if GetForegroundWindow() == window {
                let _ = SetForegroundWindow(HWND(self.owner as *mut _));
            }
        }
    }

    /// Keep the overlay warm and hidden while empty so the next toast reuses its swap chain.
    /// On the CPU path, release its DIB and scratch pixels while hidden.
    pub fn hide(&self) {
        OWNED.with(|owned| {
            if let Some(entry) = owned.borrow_mut().get_mut(&self.page.hwnd()) {
                entry.hidden = true;
            }
        });
        self.page.host().set_visible(false);
        self.page.release_cpu_buffers();
        // SAFETY: this thread's window.
        let _ = unsafe { ShowWindow(self.window(), SW_HIDE) };
    }

    /// Unhide a kept overlay and re-fit it to its owner before the next frame presents.
    pub fn show(&self) {
        let region = OWNED.with(|owned| {
            owned.borrow_mut().get_mut(&self.page.hwnd()).map(|entry| {
                entry.hidden = false;
                entry.region
            })
        });
        if let Some(region) = region {
            fit_to(&self.page, self.owner, region);
        }
        // SAFETY: this thread's window and its owner.
        unsafe {
            if IsWindowVisible(HWND(self.owner as *mut _)).as_bool() {
                let _ = ShowWindow(self.window(), SW_SHOWNOACTIVATE);
            }
        }
        self.page.host().set_visible(true);
    }

    fn window(&self) -> HWND {
        HWND(self.page.hwnd() as *mut _)
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        OWNED.with(|owned| owned.borrow_mut().remove(&self.page.hwnd()));
        looking().retain(|(overlay, _)| *overlay != self.page.hwnd());
        // SAFETY: the hook this overlay set.
        let _ = unsafe { UnhookWinEvent(self.hook) };
    }
}

/// The page area of a host window: client-pixel `[left, top, width, height]` and corner radii.
pub type Region = fn(isize) -> Option<([i32; 4], [i32; 4])>;

/// What the overlay covers in screen pixels, and its corner radii: the owner's page area, so a
/// sheet sits over the page and not a sidebar; the owner's visible frame without one.
fn cover(owner: isize, region: Region) -> ([i32; 4], [i32; 4]) {
    if let Some(([left, top, width, height], radii)) = region(owner)
        && width > 0
        && height > 0
    {
        let mut origin = POINT { x: left, y: top };
        // SAFETY: an in/out parameter for a window that may be gone.
        if unsafe { ClientToScreen(HWND(owner as *mut _), &mut origin) }.as_bool() {
            return ([origin.x, origin.y, width, height], radii);
        }
    }
    let window = HWND(owner as *mut _);
    let mut rect = RECT::default();
    // SAFETY: out-parameters on the stack, for a window that may be gone.
    unsafe {
        let framed = DwmGetWindowAttribute(
            window,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut rect as *mut RECT as *mut _,
            std::mem::size_of::<RECT>() as u32,
        );
        if framed.is_err() {
            let _ = GetWindowRect(window, &mut rect);
        }
    }
    let bounds = [
        rect.left,
        rect.top,
        rect.right - rect.left,
        rect.bottom - rect.top,
    ];
    (bounds, [corner_radius(window); 4])
}

/// Windows 11 rounds a framed window's corners, 8 pt (4 pt when asked for small ones) unless
/// it is maximized; Windows 10 answers no preference and rounds nothing.
fn corner_radius(window: HWND) -> i32 {
    let mut preference = DWM_WINDOW_CORNER_PREFERENCE(0);
    // SAFETY: out-parameter queries on a window that may be gone.
    unsafe {
        let asked = DwmGetWindowAttribute(
            window,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &mut preference as *mut DWM_WINDOW_CORNER_PREFERENCE as *mut _,
            std::mem::size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32,
        );
        if asked.is_err() || IsZoomed(window).as_bool() {
            return 0;
        }
        let framed =
            GetWindowLongPtrW(window, GWL_STYLE) & (WS_CAPTION.0 | WS_THICKFRAME.0) as isize != 0;
        let points = match preference {
            DWMWCP_ROUND => 8,
            DWMWCP_ROUNDSMALL => 4,
            DWMWCP_DEFAULT if framed => 8,
            _ => return 0,
        };
        let dpi = GetDpiForWindow(window).max(96) as i32;
        points * dpi / 96
    }
}

/// Whether the overlay `hwnd` was made for DirectComposition, which CPU frames cannot reach.
#[cfg(feature = "gpu")]
pub(crate) fn composited(hwnd: isize) -> bool {
    // SAFETY: a style query on this thread's window.
    let style = unsafe { GetWindowLongPtrW(HWND(hwnd as *mut _), GWL_EXSTYLE) };
    style & WS_EX_NOREDIRECTIONBITMAP.0 as isize != 0
}

/// The attach of the overlay `hwnd` failed: it closes, and opens next in a window for CPU frames.
#[cfg(feature = "gpu")]
pub(crate) fn reset(hwnd: isize) {
    let closed = OWNED.with(|owned| owned.borrow().get(&hwnd).map(|o| o.closed.clone()));
    if let Some(closed) = closed {
        closed();
    }
}

fn fit_to(page: &Page, owner: isize, region: Region) {
    let ([left, top, width, height], radii) = cover(owner, region);
    page.set_bounds(left, top, width, height, radii);
    place(page);
}

/// Page window `page` moved, on its thread: the overlays whose glass looks at it follow on theirs.
pub(crate) fn page_moved(page: isize) {
    let over: Vec<isize> = (looking().iter())
        .filter(|(_, beneath)| *beneath == page)
        .map(|(overlay, _)| *overlay)
        .collect();
    for overlay in over {
        if let Some(dispatcher) = crate::dispatcher_of(overlay) {
            dispatcher.post(Box::new(move || {
                if let Some(overlay) = crate::view::page_for(overlay) {
                    place(&overlay);
                }
            }));
        }
    }
}

/// Tells the renderer where the page beneath lies on `overlay`, which covers its toolbar too.
fn place(overlay: &Page) {
    let beneath = (looking().iter())
        .find(|(own, _)| *own == overlay.hwnd())
        .map(|(_, page)| *page);
    let Some(beneath) = beneath else {
        return;
    };
    let (mut cover, mut page) = (RECT::default(), RECT::default());
    // SAFETY: out-parameters on the stack, for a page window that may be gone.
    let found = unsafe {
        GetWindowRect(HWND(overlay.hwnd() as *mut _), &mut cover).is_ok()
            && GetWindowRect(HWND(beneath as *mut _), &mut page).is_ok()
    };
    if let Some(share) = found.then(|| share(cover, page)).flatten() {
        lingxia_view::renderer::beneath::place(overlay.host().adapter().token, share);
    }
}

/// `page` as `[x, y, width, height]` shares of `cover`.
fn share(cover: RECT, page: RECT) -> Option<[f32; 4]> {
    let (width, height) = (cover.right - cover.left, cover.bottom - cover.top);
    (width > 0 && height > 0).then(|| {
        [
            (page.left - cover.left) as f32 / width as f32,
            (page.top - cover.top) as f32 / height as f32,
            (page.right - page.left) as f32 / width as f32,
            (page.bottom - page.top) as f32 / height as f32,
        ]
    })
}

/// The owner moved, showed, hid or went.
unsafe extern "system" fn owner_event(
    hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    object: i32,
    child: i32,
    _: u32,
    _: u32,
) {
    if object != OBJID_WINDOW.0 || child != CHILDID_SELF as i32 {
        return;
    }
    let hook = hook.0 as isize;
    // This hook's own overlay: another overlay on the same owner hears the event on its own hook.
    let overlay = crate::in_callback(&OWNED, "owner of an overlay", |owned| {
        owned.borrow().values().find(|o| o.hook == hook).map(|o| {
            (
                o.owner,
                o.page.upgrade(),
                o.region,
                o.closed.clone(),
                o.hidden,
            )
        })
    });
    let Some((owner, page, region, closed, hidden)) = overlay.flatten() else {
        return;
    };
    // A page view under the owner moved, showed or hid (an aside opened, the page card changed):
    // the overlay fits its page area again.
    if hwnd.0 as isize != owner {
        // SAFETY: plain query on windows that may be gone.
        if event != EVENT_OBJECT_DESTROY
            && view::is_page_window(hwnd.0 as isize)
            && unsafe { IsChild(HWND(owner as *mut _), hwnd).as_bool() }
            && let Some(page) = page
        {
            fit_to(&page, owner, region);
        }
        return;
    }
    match event {
        EVENT_OBJECT_DESTROY => closed(),
        EVENT_OBJECT_LOCATIONCHANGE => {
            if let Some(page) = page {
                fit_to(&page, owner, region);
            }
        }
        EVENT_OBJECT_SHOW | EVENT_OBJECT_HIDE => {
            if let Some(page) = page {
                let shown = event == EVENT_OBJECT_SHOW && !hidden;
                // SAFETY: this thread's window.
                let _ = unsafe {
                    ShowWindow(
                        HWND(page.hwnd() as *mut _),
                        if shown { SW_SHOWNOACTIVATE } else { SW_HIDE },
                    )
                };
                // A hidden layered window takes no frame: what changed meanwhile was refused.
                if shown {
                    page.host().redraw();
                }
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::share;
    use windows::Win32::Foundation::RECT;

    #[test]
    fn a_page_below_a_toolbar_takes_its_share_of_the_overlay() {
        let rect = |left, top, right, bottom| RECT {
            left,
            top,
            right,
            bottom,
        };
        let cover = rect(100, 50, 500, 250);
        assert_eq!(share(cover, cover), Some([0.0, 0.0, 1.0, 1.0]));
        assert_eq!(
            share(cover, rect(100, 100, 500, 250)),
            Some([0.0, 0.25, 1.0, 0.75])
        );
        assert_eq!(share(rect(0, 0, 0, 0), cover), None);
    }
}
