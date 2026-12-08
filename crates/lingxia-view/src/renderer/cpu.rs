//! What a page's CPU frames keep between frames.
use crate::pixmap::Pixmap;
use std::sync::Arc;

/// What one page's CPU frames reuse: the raster's row and group buffers, and the output
/// pixmap.
#[derive(Default)]
pub struct Scratch {
    pub(crate) raster: crate::renderer::raster::Buffers,
    /// The other bands' workers'.
    pub(crate) workers: Vec<crate::renderer::raster::Buffers>,
    pub(crate) pixmap: Option<Pixmap>,
    /// The list `pixmap` was last drawn from: what the next frame diffs against.
    pub(crate) previous: Option<crate::scene::display::DisplayList>,
    /// Backdrops filtered for earlier frames, reused while what lies beneath them holds.
    pub(crate) backdrops: crate::renderer::backdrop_cache::BackdropCache<Arc<Pixmap>>,
}

impl Scratch {
    /// The page is hidden: its frames make no resampled copies of large images, which would
    /// push out the shown page's.
    pub fn set_hidden(&mut self, hidden: bool) {
        self.raster.hidden = hidden;
    }

    /// Takes back a presented frame's pixels for the next frame.
    pub fn recycle(&mut self, pixels: Pixmap) {
        self.pixmap = Some(pixels);
    }

    /// Has the next frame draw every pixel and filter every backdrop again, still over the
    /// recycled pixels.
    pub fn forget_previous(&mut self) {
        self.forget_frame();
        self.backdrops = Default::default();
    }

    /// Has the next frame draw every pixel, as a page shown again does, placing the backdrops
    /// it kept.
    pub fn forget_frame(&mut self) {
        self.previous = None;
    }

    /// The previous frame's pixels and the boxes of them `list` changes; `None` for the
    /// boxes when every pixel is drawn again.
    pub(crate) fn redraw(
        &mut self,
        list: &crate::scene::display::DisplayList,
    ) -> (Option<Pixmap>, Option<Vec<[u16; 4]>>) {
        let previous = self.previous.take();
        let pixmap = self.pixmap.take();
        let damage = match (&pixmap, &previous) {
            (Some(pixels), Some(previous))
                if (pixels.width(), pixels.height()) == (list.width, list.height) =>
            {
                list.damage_since(previous, true)
            }
            _ => None,
        };
        (pixmap, damage)
    }

    /// `list` draws exactly the last frame drawn, so a window still showing it needs nothing.
    pub fn unchanged(&self, list: &crate::scene::display::DisplayList) -> bool {
        self.previous
            .as_ref()
            .and_then(|previous| list.damage_since(previous, true))
            .is_some_and(|boxes| boxes.is_empty())
    }
}

/// One page's [`Scratch`], kept between frames; out of the lock while a frame draws.
#[derive(Default)]
pub struct PageScratch {
    scratch: std::sync::Mutex<Scratch>,
    /// Bumped by each release, so a frame drawing meanwhile does not put its scratch back.
    epoch: std::sync::atomic::AtomicU64,
    /// [`PageScratch::prepare`] ran.
    prepared: std::sync::atomic::AtomicBool,
}

/// Every live page's scratch, for memory pressure, which reaches no page by itself.
static PAGE_SCRATCHES: std::sync::Mutex<Vec<std::sync::Weak<PageScratch>>> =
    std::sync::Mutex::new(Vec::new());

impl PageScratch {
    /// A page's scratch, released with the others by [`PageScratch::release_all`].
    pub fn registered() -> Arc<Self> {
        let scratch = Arc::new(Self::default());
        let mut all = PAGE_SCRATCHES.lock().unwrap_or_else(|p| p.into_inner());
        all.retain(|weak| weak.strong_count() > 0);
        all.push(Arc::downgrade(&scratch));
        scratch
    }

    /// Before the page's first frame, while its View still runs: on a thread of its own, its
    /// `width`×`height` pixels are written once, so the first frame finds them mapped in, and
    /// the raster threads are started. Done once a page; pixels of another size go unused.
    pub fn prepare(self: &Arc<Self>, width: u16, height: u16) {
        use std::sync::atomic::Ordering;
        if width == 0 || height == 0 || self.prepared.swap(true, Ordering::AcqRel) {
            return;
        }
        let page = Arc::downgrade(self);
        let _ = std::thread::Builder::new()
            .name("lx-raster-prep".into())
            .spawn(move || {
                crate::renderer::raster::start_threads();
                let mut pixels = Pixmap::new(width, height);
                // A fresh allocation is mapped in page by page as it is first written.
                pixels.data_as_u8_slice_mut().fill(0);
                let Some(page) = page.upgrade() else {
                    return;
                };
                let mut kept = page.scratch.lock().unwrap_or_else(|p| p.into_inner());
                // A frame drawn meanwhile has pixels of its own.
                if kept.pixmap.is_none() && kept.previous.is_none() {
                    kept.pixmap = Some(pixels);
                }
            });
    }

    /// Raster thread, before a frame: the scratch and the epoch to hand back with it.
    pub fn take(&self) -> (u64, Scratch) {
        use std::sync::atomic::Ordering;
        let epoch = self.epoch.load(Ordering::Acquire);
        let scratch = std::mem::take(&mut *self.scratch.lock().unwrap_or_else(|p| p.into_inner()));
        (epoch, scratch)
    }

    /// Raster thread, after a frame: kept unless a release came meanwhile.
    pub fn put(&self, epoch: u64, scratch: Scratch) {
        use std::sync::atomic::Ordering;
        let mut kept = self.scratch.lock().unwrap_or_else(|p| p.into_inner());
        if self.epoch.load(Ordering::Acquire) == epoch {
            *kept = scratch;
        }
    }

    /// A hidden page lets go of its pixels but keeps the list they showed and its filtered
    /// backdrops, a fraction of a frame: shown again unchanged, its window still holds that
    /// frame and it draws nothing; in a new window, it draws whole without filtering again.
    pub fn release(&self) {
        self.clear(true);
    }

    fn clear(&self, keep_list: bool) {
        use std::sync::atomic::Ordering;
        let mut kept = self.scratch.lock().unwrap_or_else(|p| p.into_inner());
        self.epoch.fetch_add(1, Ordering::AcqRel);
        let previous = kept.previous.take().filter(|_| keep_list);
        let backdrops = std::mem::take(&mut kept.backdrops);
        *kept = Scratch {
            previous,
            backdrops: if keep_list {
                backdrops
            } else {
                Default::default()
            },
            ..Default::default()
        };
    }

    /// Memory pressure: every live page drops what its CPU frames reuse.
    pub fn release_all() {
        let all: Vec<_> = PAGE_SCRATCHES
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .iter()
            .filter_map(std::sync::Weak::upgrade)
            .collect();
        for scratch in all {
            scratch.clear(false);
        }
        crate::renderer::raster::release();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_prepared_page_hands_its_first_frame_pixels_of_its_size() {
        let page = PageScratch::registered();
        page.prepare(30, 20);
        // Once a page: a second call starts nothing.
        page.prepare(40, 40);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        loop {
            let size = page
                .scratch
                .lock()
                .unwrap()
                .pixmap
                .as_ref()
                .map(|p| (p.width(), p.height()));
            if let Some(size) = size {
                assert_eq!(size, (30, 20));
                break;
            }
            assert!(std::time::Instant::now() < deadline, "no pixels prepared");
            std::thread::yield_now();
        }
    }
}
