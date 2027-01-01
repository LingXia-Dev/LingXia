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

    /// [`Self::unchanged`] once the last frame's pixels were let go. While they are kept this is
    /// false without comparing, as drawing over them compares the lists itself and finds nothing
    /// to draw.
    pub fn unchanged_since_release(&self, list: &crate::scene::display::DisplayList) -> bool {
        self.pixmap.is_none() && self.unchanged(list)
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
    /// Names the page to [`PageScratch::frame`]; never 0.
    id: u64,
    scratch: std::sync::Mutex<Scratch>,
    /// Bumped by each release, so a frame drawing meanwhile does not put its scratch back.
    epoch: std::sync::atomic::AtomicU64,
    /// [`PageScratch::prepare`] ran.
    prepared: std::sync::atomic::AtomicBool,
    /// The newest frame while the page's window takes none, drawn only when it is read.
    held: std::sync::Mutex<Option<crate::scene::display::DisplayList>>,
}

/// Every live page's scratch, for memory pressure, which reaches no page by itself.
static PAGE_SCRATCHES: std::sync::Mutex<Vec<std::sync::Weak<PageScratch>>> =
    std::sync::Mutex::new(Vec::new());

impl PageScratch {
    /// A page's scratch, released with the others by [`PageScratch::release_all`].
    pub fn registered() -> Arc<Self> {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let scratch = Arc::new(Self {
            id: NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            ..Self::default()
        });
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
        if crate::viewport::dimensions("VIEW_VIEWPORT", width.into(), height.into()).is_err()
            || self.prepared.swap(true, Ordering::AcqRel)
        {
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
        *self.held.lock().unwrap_or_else(|p| p.into_inner()) = None;
        let epoch = self.epoch.load(Ordering::Acquire);
        let scratch = std::mem::take(&mut *self.scratch.lock().unwrap_or_else(|p| p.into_inner()));
        (epoch, scratch)
    }

    /// Raster thread, after a frame: kept, but for a release meanwhile, which leaves only the
    /// list it drew.
    pub fn put(&self, epoch: u64, scratch: Scratch) {
        use std::sync::atomic::Ordering;
        let mut kept = self.scratch.lock().unwrap_or_else(|p| p.into_inner());
        *kept = if self.epoch.load(Ordering::Acquire) == epoch {
            scratch
        } else {
            Scratch {
                previous: scratch.previous,
                ..Default::default()
            }
        };
    }

    /// A frame the page completed without presenting it: [`PageScratch::frame`] reads it until
    /// another is drawn.
    pub fn hold(&self, list: crate::scene::display::DisplayList) {
        *self.held.lock().unwrap_or_else(|p| p.into_inner()) = Some(list);
    }

    /// A hidden page lets go of its pixels but keeps the list they showed and its filtered
    /// backdrops, a fraction of a frame: shown again unchanged, its window still holds that
    /// frame and it draws nothing; in a new window, it draws whole without filtering again.
    pub fn release(&self) {
        self.clear(true);
    }

    /// The list always stays: [`PageScratch::frame`] reads a page that draws nothing new from it.
    fn clear(&self, keep_backdrops: bool) {
        use std::sync::atomic::Ordering;
        let mut kept = self.scratch.lock().unwrap_or_else(|p| p.into_inner());
        self.epoch.fetch_add(1, Ordering::AcqRel);
        let previous = kept.previous.take();
        let backdrops = std::mem::take(&mut kept.backdrops);
        *kept = Scratch {
            previous,
            backdrops: if keep_backdrops {
                backdrops
            } else {
                Default::default()
            },
            ..Default::default()
        };
    }

    pub fn id(&self) -> u64 {
        self.id
    }

    /// The frame page `id` last drew or held, for a window screenshot, which leaves the page's
    /// surface out: width, height and straight-alpha RGBA rows. Painted again when the page let
    /// go of its pixels; `None` before its first frame and while one draws.
    pub fn frame(id: u64) -> Option<(u32, u32, Vec<u8>)> {
        Self::read(id, false)
    }

    /// The same frame as a picture of the page alone: at the device's pixels, where the window
    /// shows it at others, and with each web view's picture in the hole it shows through.
    pub fn capture(id: u64) -> Option<(u32, u32, Vec<u8>)> {
        Self::read(id, true)
    }

    fn read(id: u64, alone: bool) -> Option<(u32, u32, Vec<u8>)> {
        let page = PAGE_SCRATCHES
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .iter()
            .filter_map(std::sync::Weak::upgrade)
            .find(|page| page.id == id)?;
        let rows = |pixels: &Pixmap| {
            (
                u32::from(pixels.width()),
                u32::from(pixels.height()),
                pixels.data_as_u8_slice().to_vec(),
            )
        };
        let held = page.held.lock().unwrap_or_else(|p| p.into_inner()).clone();
        let kept = page.scratch.lock().unwrap_or_else(|p| p.into_inner());
        let newest = held.as_ref().or(kept.previous.as_ref())?;
        let again = alone && (newest.device_raster().is_some() || newest.draws_webview());
        let (width, height, mut rgba) =
            if let (None, Some(pixels), false) = (&held, &kept.pixmap, again) {
                rows(pixels)
            } else {
                let mut list = match held {
                    Some(held) => held,
                    None => kept.previous.clone()?,
                };
                if again {
                    list.swap_raster();
                    list.web_pictures = true;
                }
                // The page's next frame takes the scratch meanwhile.
                drop(kept);
                let frame = list
                    .rasterize()
                    .inspect_err(|error| log::warn!(target: "lingxia_view", "screenshot: {error}"));
                rows(&frame.ok()?.pixels)
            };
        for pixel in rgba.as_chunks_mut::<4>().0 {
            let alpha = u16::from(pixel[3]);
            if alpha != 0 && alpha != 255 {
                for channel in &mut pixel[..3] {
                    *channel = ((u16::from(*channel) * 255 + alpha / 2) / alpha).min(255) as u8;
                }
            }
        }
        Some((width, height, rgba))
    }

    /// [`PageScratch::capture`] as a PNG, for automation screenshots on the CPU path.
    pub fn screenshot_png(id: u64) -> Result<Option<Vec<u8>>, String> {
        use image::ImageEncoder;
        let Some((width, height, pixels)) = Self::capture(id) else {
            return Ok(None);
        };
        let mut png = Vec::new();
        image::codecs::png::PngEncoder::new(&mut png)
            .write_image(&pixels, width, height, image::ExtendedColorType::Rgba8)
            .map_err(|e| format!("VIEW_SURFACE: screenshot: {e}"))?;
        Ok(Some(png))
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

    #[test]
    fn a_screenshot_reads_the_frame_a_page_last_drew_with_its_alpha_undone() {
        let page = PageScratch::registered();
        assert!(PageScratch::frame(page.id()).is_none(), "nothing drawn yet");
        let module = crate::session::tests::source("function render(){return h('view',{})}");
        let display = crate::ViewSession::new(&module)
            .unwrap()
            .layout(2, 1, 1.0)
            .unwrap();
        let (epoch, mut scratch) = page.take();
        let frame = display.rasterize_with(&mut scratch).unwrap();
        assert!(
            PageScratch::frame(page.id()).is_none(),
            "a frame drawing has the scratch"
        );
        let mut pixels = frame.pixels;
        // Half-transparent red, premultiplied, beside clear.
        pixels
            .data_as_u8_slice_mut()
            .copy_from_slice(&[128, 0, 0, 128, 0, 0, 0, 0]);
        scratch.recycle(pixels);
        page.put(epoch, scratch);
        assert_eq!(
            PageScratch::frame(page.id()),
            Some((2, 1, vec![255, 0, 0, 128, 0, 0, 0, 0]))
        );
    }

    #[test]
    fn a_page_that_let_go_of_its_pixels_still_reads_as_the_frame_it_drew() {
        let module = crate::session::tests::source(
            "function render(){return h('view',{style:{height:1,backgroundColor:'#ff0000'}})}",
        );
        let display = crate::ViewSession::new(&module)
            .unwrap()
            .layout(1, 1, 1.0)
            .unwrap();
        let drawn = Some((1, 1, vec![255, 0, 0, 255]));
        // Memory pressure and hiding, each after a frame and while one draws.
        for (keep_backdrops, drawing) in
            [(false, false), (true, false), (false, true), (true, true)]
        {
            let page = PageScratch::registered();
            let (epoch, mut scratch) = page.take();
            let frame = display.clone().rasterize_with(&mut scratch).unwrap();
            scratch.recycle(frame.pixels);
            if drawing {
                page.clear(keep_backdrops);
            }
            page.put(epoch, scratch);
            if !drawing {
                page.clear(keep_backdrops);
            }
            assert!(page.scratch.lock().unwrap().pixmap.is_none());
            assert_eq!(PageScratch::frame(page.id()), drawn);
            assert_eq!(PageScratch::frame(page.id()), drawn, "read again");
        }
    }

    #[test]
    fn a_capture_shows_web_views_and_the_device_s_own_pixels() {
        let module = crate::session::tests::source(
            "function render(){return h('view',{style:{width:40,height:40,backgroundColor:'#ff0000'}},h('webview',{id:'w','aria-label':'W',src:'https://example.com/',style:{width:40,height:20}}))}",
        );
        let mut view = crate::ViewSession::new(&module).unwrap();
        let list = view.layout(40, 40, 1.0).unwrap();
        let web = list.nodes.iter().find_map(|node| node.webview.clone());
        let web = web.unwrap();
        crate::scene::webview::set_ready(web.scope, &web.web_id, true);
        let mut green = Pixmap::new(20, 10);
        for pixel in green.data_as_u8_slice_mut().as_chunks_mut::<4>().0 {
            *pixel = [0, 255, 0, 255];
        }
        let key = crate::scene::webview::make_key(web.scope, &web.web_id);
        assert!(view.bind_web_picture(&key, crate::scene::image::Bitmap::from_pixels(green)));
        let mut list = view.layout(40, 40, 1.0).unwrap();
        list.raster_at(0.5);
        let page = PageScratch::registered();
        let (epoch, mut scratch) = page.take();
        let frame = list.rasterize_with(&mut scratch).unwrap();
        scratch.recycle(frame.pixels);
        page.put(epoch, scratch);
        let at = |(width, _, rgba): &(u32, u32, Vec<u8>), x: usize, y: usize| {
            let at = (y * *width as usize + x) * 4;
            rgba[at..at + 4].to_vec()
        };
        let shown = PageScratch::frame(page.id()).unwrap();
        assert_eq!((shown.0, shown.1), (20, 20), "as its window shows it");
        assert_eq!(at(&shown, 10, 5)[3], 0, "the hole");
        let captured = PageScratch::capture(page.id()).unwrap();
        assert_eq!((captured.0, captured.1), (40, 40));
        assert_eq!(at(&captured, 20, 10), [0, 255, 0, 255], "its picture");
        assert_eq!(at(&captured, 20, 30), [255, 0, 0, 255]);
        crate::scene::webview::set_ready(web.scope, &web.web_id, false);
    }

    #[test]
    fn a_page_whose_window_is_covered_reads_as_the_frame_it_held() {
        let page = PageScratch::registered();
        let list = |color: &str| {
            let module = crate::session::tests::source(&format!(
                "function render(){{return h('view',{{style:{{height:1,backgroundColor:'{color}'}}}})}}"
            ));
            crate::ViewSession::new(&module)
                .unwrap()
                .layout(1, 1, 1.0)
                .unwrap()
        };
        let draw = |color| {
            let (epoch, mut scratch) = page.take();
            let frame = list(color).rasterize_with(&mut scratch).unwrap();
            scratch.recycle(frame.pixels);
            page.put(epoch, scratch);
        };
        let read = || PageScratch::frame(page.id()).unwrap().2;
        draw("#ff0000");
        page.hold(list("#0000ff"));
        assert_eq!(read(), [0, 0, 255, 255]);
        assert_eq!(
            read(),
            [0, 0, 255, 255],
            "read again, it is still the newest"
        );
        draw("#00ff00");
        assert_eq!(read(), [0, 255, 0, 255]);
    }
}
