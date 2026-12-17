//! A page's DirectComposition tree. Its frames show above the page's child windows, so a
//! `<webview>` surface window under a transparent cutout shows through, as under a Metal layer.

#[cfg(feature = "gpu")]
use std::collections::HashMap;
#[cfg(feature = "gpu")]
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};
#[cfg(feature = "gpu")]
use windows::Win32::Foundation::HWND;
#[cfg(feature = "gpu")]
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
#[cfg(feature = "gpu")]
use windows::Win32::Graphics::DirectComposition::{
    DCOMPOSITION_BITMAP_INTERPOLATION_MODE_INHERIT, DCOMPOSITION_BITMAP_INTERPOLATION_MODE_LINEAR,
    DCompositionCreateDevice2, IDCompositionClip, IDCompositionDesktopDevice,
    IDCompositionScaleTransform, IDCompositionTarget, IDCompositionTransform, IDCompositionVisual,
    IDCompositionVisual2,
};
#[cfg(feature = "gpu")]
use windows::core::Interface;

#[cfg(any(feature = "gpu", test))]
struct ScaleState {
    window: (u32, u32),
    presented: Option<(u32, u32)>,
    scaled: bool,
}

#[cfg(feature = "gpu")]
pub(crate) struct Tree {
    device: IDCompositionDesktopDevice,
    _target: IDCompositionTarget,
    root: IDCompositionVisual2,
    frames: IDCompositionVisual2,
    scale: IDCompositionScaleTransform,
    /// Held across each change and commit: the render thread commits a new swapchain or
    /// presented size while the page's thread resizes or clips the visual.
    busy: Mutex<ScaleState>,
}

#[cfg(feature = "gpu")]
// SAFETY: DirectComposition objects are not bound to a thread; `busy` serializes their use.
unsafe impl Send for Tree {}
#[cfg(feature = "gpu")]
unsafe impl Sync for Tree {}

/// Each page window's tree.
#[cfg(feature = "gpu")]
static TREES: LazyLock<Mutex<HashMap<isize, Arc<Tree>>>> = LazyLock::new(Default::default);

#[cfg(feature = "gpu")]
fn trees() -> MutexGuard<'static, HashMap<isize, Arc<Tree>>> {
    TREES.lock().unwrap_or_else(|p| p.into_inner())
}

/// `page`'s tree, made on first use on the page's thread; `None` where DirectComposition is
/// unavailable.
#[cfg(feature = "gpu")]
pub(crate) fn tree(page: isize) -> Option<Arc<Tree>> {
    if let Some(tree) = existing(page) {
        return Some(tree);
    }
    let tree = match Tree::new(page) {
        Ok(tree) => Arc::new(tree),
        Err(error) => {
            log::warn!(target: "lingxia_view", "page composition unavailable: {error}");
            return None;
        }
    };
    trees().insert(page, tree.clone());
    Some(tree)
}

#[cfg(feature = "gpu")]
pub(crate) fn existing(page: isize) -> Option<Arc<Tree>> {
    trees().get(&page).cloned()
}

pub(crate) fn forget(page: isize) {
    #[cfg(feature = "gpu")]
    trees().remove(&page);
    #[cfg(not(feature = "gpu"))]
    let _ = page;
}

pub(crate) fn commit(page: isize) {
    #[cfg(feature = "gpu")]
    {
        let Some(tree) = existing(page) else {
            return;
        };
        let _busy = tree.busy.lock().unwrap_or_else(|p| p.into_inner());
        tree.commit_now();
    }
    #[cfg(not(feature = "gpu"))]
    let _ = page;
}

/// Fits the currently presented swapchain buffer across `width`×`height` immediately during a
/// live resize until the render thread presents a buffer drawn at the new geometry.
pub(crate) fn set_window_size(page: isize, width: u32, height: u32) {
    #[cfg(feature = "gpu")]
    {
        let Some(tree) = existing(page) else {
            return;
        };
        let mut state = tree.busy.lock().unwrap_or_else(|p| p.into_inner());
        if state.window == (width, height) {
            return;
        }
        state.window = (width, height);
        if tree.sync_transform(&mut state) {
            tree.commit_now();
        }
    }
    #[cfg(not(feature = "gpu"))]
    let _ = (page, width, height);
}

/// Frames stop above `top` (window pixels), where a child window's panel shows; `None` shows
/// them whole. Applied on `root` so window-pixel clipping stays exact while `frames` scales.
pub(crate) fn clip_above(page: isize, top: Option<f32>) {
    #[cfg(feature = "gpu")]
    {
        let Some(tree) = existing(page) else {
            return;
        };
        let _busy = tree.busy.lock().unwrap_or_else(|p| p.into_inner());
        // SAFETY: plain DirectComposition calls on live objects.
        let _ = unsafe {
            match top {
                Some(top) => tree.root.SetClip2(&D2D_RECT_F {
                    left: 0.0,
                    top: 0.0,
                    right: f32::MAX,
                    bottom: top,
                }),
                None => tree.root.SetClip(None::<&IDCompositionClip>),
            }
        };
        tree.commit_now();
    }
    #[cfg(not(feature = "gpu"))]
    let _ = (page, top);
}

#[cfg(feature = "gpu")]
impl Tree {
    fn new(page: isize) -> windows::core::Result<Self> {
        let window = crate::view::client_size(page);
        // SAFETY: plain DirectComposition calls; the target lives no longer than the window
        // it is made for, which drops the tree when it goes.
        unsafe {
            let device: IDCompositionDesktopDevice =
                DCompositionCreateDevice2(None::<&windows::core::IUnknown>)?;
            let target = device.CreateTargetForHwnd(HWND(page as *mut _), true)?;
            let root = device.CreateVisual()?;
            let frames = device.CreateVisual()?;
            let scale = device.CreateScaleTransform()?;
            root.AddVisual(&frames, false, None::<&IDCompositionVisual>)?;
            target.SetRoot(&root)?;
            device.Commit()?;
            Ok(Self {
                device,
                _target: target,
                root,
                frames,
                scale,
                busy: Mutex::new(ScaleState {
                    window,
                    presented: None,
                    scaled: false,
                }),
            })
        }
    }

    fn sync_transform(&self, state: &mut ScaleState) -> bool {
        match state.desired_scale() {
            Some((sx, sy)) => {
                // SAFETY: updates this tree's live scale transform and visual.
                unsafe {
                    let _ = self.scale.SetScaleX2(sx);
                    let _ = self.scale.SetScaleY2(sy);
                    if !state.scaled {
                        let _ = self.frames.SetBitmapInterpolationMode(
                            DCOMPOSITION_BITMAP_INTERPOLATION_MODE_LINEAR,
                        );
                        let _ = self.frames.SetTransform(&self.scale);
                        state.scaled = true;
                    }
                }
                true
            }
            None if state.scaled => {
                // SAFETY: restores 1:1 presentation on this tree's live visual.
                unsafe {
                    let _ = self.frames.SetTransform(None::<&IDCompositionTransform>);
                    let _ = self
                        .frames
                        .SetBitmapInterpolationMode(DCOMPOSITION_BITMAP_INTERPOLATION_MODE_INHERIT);
                }
                state.scaled = false;
                true
            }
            None => false,
        }
    }

    fn commit_now(&self) {
        // SAFETY: commits this tree's own device.
        if let Err(error) = unsafe { self.device.Commit() } {
            log::warn!(target: "lingxia_view", "page composition commit: {error}");
        }
    }
}

#[cfg(any(feature = "gpu", test))]
impl ScaleState {
    fn desired_scale(&self) -> Option<(f32, f32)> {
        let (ww, wh) = self.window;
        let (pw, ph) = self.presented?;
        if ww == 0 || wh == 0 || pw == 0 || ph == 0 || (ww, wh) == (pw, ph) {
            return None;
        }
        Some((ww as f32 / pw as f32, wh as f32 / ph as f32))
    }
}

#[cfg(feature = "gpu")]
// SAFETY: the visual is owned by this value's composition tree.
unsafe impl lingxia_view::renderer::gpu::CompositionVisual for Tree {
    fn visual(&self) -> std::ptr::NonNull<std::ffi::c_void> {
        std::ptr::NonNull::new(self.frames.as_raw()).expect("a live visual")
    }

    fn commit(&self) {
        let _busy = self.busy.lock().unwrap_or_else(|p| p.into_inner());
        self.commit_now();
    }

    fn presented(&self, width: u32, height: u32) {
        let mut state = self.busy.lock().unwrap_or_else(|p| p.into_inner());
        let first = state.presented.is_none();
        state.presented = Some((width, height));
        if self.sync_transform(&mut state) || first {
            self.commit_now();
        }
    }

    fn reset(&self) {
        let mut state = self.busy.lock().unwrap_or_else(|p| p.into_inner());
        state.presented = None;
        if self.sync_transform(&mut state) {
            self.commit_now();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::ScaleState;

    #[test]
    fn scale_state_tracks_resize_grow_shrink_and_catchup_to_rest() {
        let mut state = ScaleState {
            window: (900, 600),
            presented: None,
            scaled: false,
        };
        assert_eq!(state.desired_scale(), None, "unpresented surface stays 1:1");

        state.presented = Some((900, 600));
        assert_eq!(state.desired_scale(), None, "matching geometry stays 1:1");

        state.window = (1080, 720);
        assert_eq!(state.desired_scale(), Some((1.2, 1.2)), "drag larger");

        state.window = (1170, 780);
        state.presented = Some((1080, 720));
        assert_eq!(
            state.desired_scale(),
            Some((1170.0 / 1080.0, 780.0 / 720.0)),
            "in-flight intermediate frame scales to latest window size"
        );

        state.presented = Some((1170, 780));
        assert_eq!(state.desired_scale(), None, "caught up to rest");

        state.window = (780, 520);
        assert_eq!(
            state.desired_scale(),
            Some((780.0 / 1170.0, 520.0 / 780.0)),
            "drag smaller scales smoothly instead of top-left clipping"
        );
    }
}
