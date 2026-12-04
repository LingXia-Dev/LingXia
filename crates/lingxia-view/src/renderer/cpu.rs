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
    pixmap: Option<Pixmap>,
}

impl Scratch {
    /// The frame fills every pixel first, so a recycled pixmap needs no clearing.
    pub(crate) fn pixmap(&mut self, width: u16, height: u16) -> Pixmap {
        self.pixmap
            .take()
            .filter(|pixels| pixels.width() == width && pixels.height() == height)
            .unwrap_or_else(|| Pixmap::new(width, height))
    }

    /// Takes back a presented frame's pixels for the next frame.
    pub fn recycle(&mut self, pixels: Pixmap) {
        self.pixmap = Some(pixels);
    }
}

/// One page's [`Scratch`], kept between frames; out of the lock while a frame draws.
#[derive(Default)]
pub struct PageScratch {
    scratch: std::sync::Mutex<Scratch>,
    /// Bumped by each release, so a frame drawing meanwhile does not put its scratch back.
    epoch: std::sync::atomic::AtomicU64,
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

    pub fn release(&self) {
        use std::sync::atomic::Ordering;
        let mut kept = self.scratch.lock().unwrap_or_else(|p| p.into_inner());
        self.epoch.fetch_add(1, Ordering::AcqRel);
        *kept = Default::default();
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
            scratch.release();
        }
        crate::renderer::raster::release();
    }
}
