//! CPU frames of a page holding a `<webview>`. GDI paints a page beneath its child windows, so
//! such a page shows on a DirectComposition surface above them, clear where a web view's window
//! shows through, as a GPU page's swapchain does.
//!
//! The surface is written through Direct3D's own CPU rasterizer (WARP), which touches no graphics
//! driver. It lives while the page holds a web view and is on screen.
use lingxia_view::renderer::change::Change;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::collections::hash_map::Entry;
use windows::Win32::Foundation::{HMODULE, HWND, POINT, RECT};
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE, D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BOX, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice,
    ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D,
};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice2, IDCompositionClip, IDCompositionDesktopDevice, IDCompositionSurface,
    IDCompositionTarget, IDCompositionVisual2,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM,
};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::UI::WindowsAndMessaging::{IsWindow, IsWindowVisible};
use windows::core::Interface;

struct Layer {
    context: ID3D11DeviceContext,
    device: IDCompositionDesktopDevice,
    _target: IDCompositionTarget,
    visual: IDCompositionVisual2,
    surface: Option<(IDCompositionSurface, u32, u32)>,
}

thread_local! {
    /// No layer could be made for this thread's pages: not tried again for every frame.
    static UNAVAILABLE: Cell<bool> = const { Cell::new(false) };
    /// Each page window's layer, on its page's thread.
    static LAYERS: RefCell<HashMap<isize, Layer>> = RefCell::new(HashMap::new());
}

impl Layer {
    fn new(page: isize) -> windows::core::Result<Self> {
        Self::on(page, D3D_DRIVER_TYPE_WARP).or_else(|error| {
            log::warn!(target: "lingxia_view", "page composition without a driver: {error}");
            Self::on(page, D3D_DRIVER_TYPE_HARDWARE)
        })
    }

    fn on(page: isize, driver: D3D_DRIVER_TYPE) -> windows::core::Result<Self> {
        let (mut direct, mut context) = (None::<ID3D11Device>, None);
        // SAFETY: plain Direct3D and DirectComposition calls; the target goes with the layer,
        // which goes before or with its window.
        unsafe {
            D3D11CreateDevice(
                None,
                driver,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut direct),
                None,
                Some(&mut context),
            )?;
            let direct = direct.ok_or_else(windows::core::Error::empty)?;
            let device: IDCompositionDesktopDevice =
                DCompositionCreateDevice2(&direct.cast::<IDXGIDevice>()?)?;
            let target = device.CreateTargetForHwnd(HWND(page as *mut _), true)?;
            let visual = device.CreateVisual()?;
            target.SetRoot(&visual)?;
            Ok(Self {
                context: context.ok_or_else(windows::core::Error::empty)?,
                device,
                _target: target,
                visual,
                surface: None,
            })
        }
    }

    /// Whether `change` is on its way to the screen; a partial one needs the frame before it.
    fn write(&mut self, change: &Change) -> windows::core::Result<bool> {
        let size = (change.width, change.height);
        let held = (self.surface.as_ref()).is_some_and(|(_, w, h)| (*w, *h) == size);
        if !held && !change.is_whole() {
            return Ok(false);
        }
        if change.is_empty() {
            return Ok(true);
        }
        let [left, top, right, bottom] = change.area;
        let rect = RECT {
            left: left as i32,
            top: top as i32,
            right: right as i32,
            bottom: bottom as i32,
        };
        // SAFETY: `change.bgra` holds `area`'s rows; the texture is ours from Begin to EndDraw,
        // which grants `rect` at `at`.
        unsafe {
            if !held {
                let surface = self.device.CreateSurface(
                    size.0,
                    size.1,
                    DXGI_FORMAT_B8G8R8A8_UNORM,
                    DXGI_ALPHA_MODE_PREMULTIPLIED,
                )?;
                self.surface = Some((surface, size.0, size.1));
            }
            let Some((surface, ..)) = &self.surface else {
                return Ok(false);
            };
            let mut at = POINT::default();
            let texture: ID3D11Texture2D = surface.BeginDraw(Some(&rect), &mut at)?;
            let (x, y) = (at.x as u32, at.y as u32);
            self.context.UpdateSubresource(
                &texture,
                0,
                Some(&D3D11_BOX {
                    left: x,
                    top: y,
                    front: 0,
                    right: x + right - left,
                    bottom: y + bottom - top,
                    back: 1,
                }),
                change.bgra.as_ptr().cast(),
                (right - left) * 4,
                0,
            );
            surface.EndDraw()?;
            if !held {
                // Written first: a new surface never shows empty.
                self.visual.SetContent(surface)?;
            }
            self.device.Commit()?;
        }
        Ok(true)
    }
}

/// Shows `change` above the child windows of `page`. `None` where no such surface can be made:
/// the page shows no web view then. `Some(false)` when a partial change misses its frame, the page
/// is closed, or nobody sees it, unless a hidden one is `due` a frame to show its window with.
pub(crate) fn present(page: isize, change: &Change, due: bool) -> Option<bool> {
    let window = HWND(page as *mut _);
    // SAFETY: queries, for a window that may be gone.
    let (open, seen) = unsafe {
        (
            IsWindow(Some(window)).as_bool(),
            IsWindowVisible(window).as_bool(),
        )
    };
    if !open || !(seen || due) {
        return Some(false);
    }
    let held = LAYERS.with_borrow(|layers| layers.contains_key(&page));
    let shown = write(page, change);
    if !held && shown == Some(true) {
        // A failed page's panel keeps its place above the new layer.
        crate::recovery::layout(page);
    }
    shown
}

fn write(page: isize, change: &Change) -> Option<bool> {
    LAYERS.with_borrow_mut(|layers| {
        let (mut held, new) = match layers.entry(page) {
            Entry::Occupied(held) => (held, false),
            Entry::Vacant(_) if UNAVAILABLE.get() => return None,
            Entry::Vacant(place) => {
                // A window takes one composition target above its children.
                crate::composition::forget(page);
                match Layer::new(page) {
                    Ok(layer) => (place.insert_entry(layer), true),
                    Err(error) => {
                        log::warn!(target: "lingxia_view", "page composition unavailable: {error}");
                        UNAVAILABLE.set(true);
                        return None;
                    }
                }
            }
        };
        match held.get_mut().write(change) {
            Ok(shown) => Some(shown),
            Err(error) => {
                log::warn!(target: "lingxia_view", "page composition: {error}");
                held.remove();
                if new {
                    UNAVAILABLE.set(true);
                    return None;
                }
                // A lost device among others; the next frame, sent whole, makes the layer anew.
                Some(false)
            }
        }
    })
}

/// Whether `page`'s frames can show above its child windows: they do, or nothing says they
/// could not. A hidden page has no layer, which says nothing about it.
pub(crate) fn available(page: isize) -> bool {
    !UNAVAILABLE.get() || LAYERS.with_borrow(|layers| layers.contains_key(&page))
}

/// As when the next layer cannot be made.
#[cfg(test)]
pub(crate) fn lose() {
    UNAVAILABLE.set(true);
}

/// Lets go of `page`'s layer and its pixels.
pub(crate) fn release(page: isize) {
    LAYERS.with_borrow_mut(|layers| layers.remove(&page));
}

/// [`crate::composition::clip_above`] for a CPU page.
pub(crate) fn clip_above(page: isize, top: Option<f32>) {
    LAYERS.with_borrow(|layers| {
        let Some(layer) = layers.get(&page) else {
            return;
        };
        // SAFETY: plain DirectComposition calls on live objects.
        let _ = unsafe {
            match top {
                Some(top) => layer.visual.SetClip2(&D2D_RECT_F {
                    left: 0.0,
                    top: 0.0,
                    right: f32::MAX,
                    bottom: top,
                }),
                None => layer.visual.SetClip(None::<&IDCompositionClip>),
            }
            .and_then(|()| layer.device.Commit())
        };
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, SW_HIDE, SW_SHOWNOACTIVATE, ShowWindow, WINDOW_EX_STYLE,
        WS_POPUP,
    };
    use windows::core::w;

    fn change(size: [u32; 2], area: [u32; 4]) -> Change {
        Change {
            width: size[0],
            height: size[1],
            area,
            bgra: vec![0; ((area[2] - area[0]) * (area[3] - area[1]) * 4) as usize],
        }
    }

    #[test]
    fn a_layer_takes_partial_frames_only_over_a_whole_one_of_their_size() {
        // SAFETY: a window of this thread, destroyed below.
        let window = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                None,
                WS_POPUP,
                0,
                0,
                64,
                48,
                None,
                None,
                None,
                None,
            )
        }
        .unwrap();
        let page = window.0 as isize;
        let whole = || change([64, 48], [0, 0, 64, 48]);
        let part = || change([64, 48], [8, 8, 24, 16]);
        let show = |how| {
            // SAFETY: made above.
            let _ = unsafe { ShowWindow(window, how) };
        };
        assert_eq!(
            present(page, &whole(), false),
            Some(false),
            "nobody sees it"
        );
        show(SW_SHOWNOACTIVATE);
        let first = present(page, &part(), false);
        if first.is_none() {
            eprintln!("no desktop to compose on: skipped");
            return;
        }
        assert_eq!(first, Some(false), "nothing beneath it");
        assert_eq!(present(page, &whole(), false), Some(true));
        assert_eq!(present(page, &part(), false), Some(true));
        assert_eq!(
            present(page, &change([32, 48], [0, 0, 8, 8]), false),
            Some(false)
        );
        release(page);
        assert_eq!(present(page, &part(), false), Some(false), "let go of");
        release(page);
        show(SW_HIDE);
        assert_eq!(present(page, &whole(), false), Some(false), "hidden");
        assert_eq!(present(page, &whole(), true), Some(true), "due its first");
        release(page);
        // SAFETY: made above.
        let _ = unsafe { DestroyWindow(window) };
        assert_eq!(present(page, &whole(), false), Some(false), "closed");
        assert_eq!(present(page, &whole(), true), Some(false), "closed");
        assert!(
            available(page),
            "a page that is gone says nothing about the others"
        );
    }
}
