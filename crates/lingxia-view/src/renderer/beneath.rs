//! What a window overlay's glass looks at. The overlay is a surface of its own and holds nothing
//! of the page under it, so its glass samples the frame that page has on screen, straight from the
//! page's texture on the device they share.
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

type Redraw = Arc<dyn Fn() + Send + Sync>;
type Trim = Box<dyn FnOnce() + Send>;
type Place = [f32; 4];

#[derive(Default)]
struct Pages {
    /// Each page's presenter, by page token.
    presenters: HashMap<i64, u64>,
    /// The page under each overlay, by the overlay's token.
    beneath: HashMap<i64, i64>,
    /// Where an overlay's page lies on it, as shares of its width and height; the whole of it
    /// where the host says nothing.
    places: HashMap<i64, Place>,
    /// The page each overlay looked at before, and its place, until the new one can be seen.
    before: HashMap<i64, (i64, Option<Place>)>,
    /// Redraws each overlay whose last frame had glass to look through.
    watching: HashMap<i64, Redraw>,
    /// How to trim each presenter whose page hid while an overlay's glass still shows it.
    owed: HashMap<u64, Trim>,
}

impl Pages {
    /// Whether some overlay's glass shows `presenter`'s page, or did until its own page draws.
    fn shows(&self, presenter: u64) -> bool {
        self.watching.keys().any(|overlay| {
            let before = self.before.get(overlay).map(|(page, _)| page);
            (self.beneath.get(overlay).into_iter().chain(before))
                .any(|page| self.presenters.get(page) == Some(&presenter))
        })
    }

    /// The trims no overlay holds back any more, to run once this lock is let go.
    fn due(&mut self) -> Vec<Trim> {
        let due: Vec<u64> = (self.owed.keys().copied())
            .filter(|presenter| !self.shows(*presenter))
            .collect();
        due.iter().filter_map(|id| self.owed.remove(id)).collect()
    }
}

fn run(trims: Vec<Trim>) {
    for trim in trims {
        trim();
    }
}

static PAGES: Mutex<Option<Pages>> = Mutex::new(None);

fn pages() -> MutexGuard<'static, Option<Pages>> {
    PAGES.lock().unwrap_or_else(|p| p.into_inner())
}

/// Page `page` lies under overlay `overlay`, or `None`: its glass is solid. Any thread.
pub fn set(overlay: i64, page: Option<i64>) {
    let (redraw, due) = {
        let mut pages = pages();
        let pages = pages.get_or_insert_default();
        let before = match page {
            Some(page) => pages.beneath.insert(overlay, page),
            None => pages.beneath.remove(&overlay),
        };
        if before == page {
            return;
        }
        let place = pages.places.remove(&overlay);
        match (before, page) {
            // Two switches in a row: the first page is still the one seen.
            (Some(before), Some(_)) => {
                pages.before.entry(overlay).or_insert((before, place));
            }
            _ => {
                pages.before.remove(&overlay);
            }
        }
        // On screen again, a page needs what its trim would drop.
        if let Some(presenter) = page.and_then(|page| pages.presenters.get(&page)) {
            pages.owed.remove(presenter);
        }
        // The page may have drawn its last frame already, before it came on screen.
        (pages.watching.get(&overlay).cloned(), pages.due())
    };
    run(due);
    if let Some(redraw) = redraw {
        redraw();
    }
}

/// `presenter`'s page is hidden: runs `trim`, or keeps it until no overlay's glass shows that page.
/// `trim` runs on any thread.
pub fn trim(presenter: u64, trim: impl FnOnce() + Send + 'static) {
    {
        let mut pages = pages();
        let pages = pages.get_or_insert_default();
        if pages.shows(presenter) {
            pages.owed.insert(presenter, Box::new(trim));
            return;
        }
    }
    trim();
}

/// The page under `overlay` covers `[x, y, w, h]` of it, each a share of its size. Any thread.
pub fn place(overlay: i64, box_: Place) {
    let redraw = {
        let mut pages = pages();
        let pages = pages.get_or_insert_default();
        if pages.places.insert(overlay, box_) == Some(box_) {
            return;
        }
        pages.watching.get(&overlay).cloned()
    };
    if let Some(redraw) = redraw {
        redraw();
    }
}

/// Overlay `overlay` drew a frame: `redraw` draws another when its page shows a new one. `None`
/// where nothing in the frame looks at the page.
pub(crate) fn watch(overlay: i64, redraw: Option<Redraw>) {
    let due = {
        let mut pages = pages();
        let pages = pages.get_or_insert_default();
        match redraw {
            Some(redraw) => pages.watching.insert(overlay, redraw),
            None => pages.watching.remove(&overlay),
        };
        pages.due()
    };
    run(due);
}

/// `presenter` has a new frame on screen: the overlays over it follow. No presenter is locked.
#[cfg(feature = "gpu")]
pub fn shown(presenter: u64) {
    let redraws: Vec<Redraw> = {
        let pages = pages();
        let Some(pages) = pages.as_ref() else { return };
        (pages.watching.iter())
            .filter(|(overlay, _)| {
                (pages.beneath.get(overlay))
                    .is_some_and(|page| pages.presenters.get(page) == Some(&presenter))
            })
            .map(|(_, redraw)| redraw.clone())
            .collect()
    };
    for redraw in redraws {
        redraw();
    }
}

/// Page `token` draws on `presenter`; a page on the CPU has none and pays nothing.
pub fn presents(token: i64, presenter: u64) {
    if presenter == 0 {
        return;
    }
    pages()
        .get_or_insert_default()
        .presenters
        .insert(token, presenter);
}

/// Page `token` is gone.
pub fn gone(token: i64) {
    let due = {
        let mut pages = pages();
        let Some(pages) = pages.as_mut() else { return };
        if let Some(presenter) = pages.presenters.remove(&token) {
            pages.owed.remove(&presenter);
        }
        pages.beneath.remove(&token);
        pages.places.remove(&token);
        pages.before.remove(&token);
        pages.watching.remove(&token);
        pages.due()
    };
    run(due);
}

/// The presenter of the page under `overlay` and where that page lies on it, then the same of the
/// one it looked at before while that is still the one to see.
#[cfg(feature = "gpu")]
fn under(overlay: i64) -> [Option<(u64, Place)>; 2] {
    let pages = pages();
    let Some(pages) = pages.as_ref() else {
        return [None; 2];
    };
    let find = |page: &i64, place: Option<Place>| {
        let presenter = *pages.presenters.get(page)?;
        Some((presenter, place.unwrap_or([0.0, 0.0, 1.0, 1.0])))
    };
    [
        (pages.beneath.get(&overlay))
            .and_then(|page| find(page, pages.places.get(&overlay).copied())),
        (pages.before.get(&overlay)).and_then(|(page, place)| find(page, *place)),
    ]
}

/// Overlay `overlay` sees its own page: the one before is let go.
#[cfg(feature = "gpu")]
fn sees_its_page(overlay: i64) {
    let due = {
        let mut pages = pages();
        let Some(pages) = pages.as_mut() else { return };
        match pages.before.remove(&overlay) {
            Some(_) => pages.due(),
            None => return,
        }
    };
    run(due);
}

/// Makes `display` a frame of overlay `overlay`, drawn on `presenter`; `find` looks a presenter up.
#[cfg(feature = "gpu")]
pub fn see_through(
    display: &mut crate::DisplayList,
    overlay: i64,
    presenter: u64,
    find: impl Fn(u64) -> Option<std::sync::Arc<Mutex<super::gpu::Presenter>>>,
) {
    let size = (display.width, display.height);
    let look = |(page, place): (u64, Place)| {
        let own = find(presenter)?;
        let device = own.lock().unwrap_or_else(|p| p.into_inner()).device()?;
        let shown = find(page)?;
        shown
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .underlay(page, &device)
            .map(|under| under.at(place))
            .filter(|under| under.covers(size.0, size.1))
    };
    if display.has_see_through_glass() {
        let [page, before] = under(overlay);
        display.underlay = page.and_then(look);
        if display.underlay.is_some() {
            sees_its_page(overlay);
        } else {
            display.underlay = before.and_then(look);
        }
    }
    display.set_see_through();
}

#[cfg(test)]
mod tests {
    #[cfg(feature = "gpu")]
    #[test]
    fn an_overlay_finds_its_page_until_either_goes() {
        super::presents(901, 7);
        assert_eq!(super::under(-901), [None; 2]);
        super::set(-901, Some(901));
        assert_eq!(super::under(-901)[0], Some((7, [0.0, 0.0, 1.0, 1.0])));
        super::place(-901, [0.0, 0.1, 1.0, 0.9]);
        assert_eq!(super::under(-901)[0], Some((7, [0.0, 0.1, 1.0, 0.9])));
        super::gone(901);
        assert_eq!(super::under(-901), [None; 2]);
        super::presents(901, 8);
        super::set(-901, None);
        assert_eq!(super::under(-901), [None; 2]);
        super::gone(901);
        super::gone(-901);
    }

    /// The page left behind keeps what the overlay's glass shows until the new one can be seen.
    #[cfg(feature = "gpu")]
    #[test]
    fn a_page_is_trimmed_once_no_overlay_shows_it() {
        use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
        static TRIMS: AtomicU32 = AtomicU32::new(0);
        let trim = |presenter| {
            super::trim(presenter, || {
                TRIMS.fetch_add(1, SeqCst);
            })
        };
        super::presents(911, 71);
        super::presents(912, 72);
        super::set(-911, Some(911));
        super::place(-911, [0.0, 0.1, 1.0, 0.9]);
        trim(71);
        assert_eq!(TRIMS.load(SeqCst), 1, "the overlay has no glass");
        super::watch(-911, Some(std::sync::Arc::new(|| {})));
        super::set(-911, Some(912));
        trim(71);
        assert_eq!(TRIMS.load(SeqCst), 1);
        let before = Some((71, [0.0, 0.1, 1.0, 0.9]));
        assert_eq!(
            super::under(-911),
            [Some((72, [0.0, 0.0, 1.0, 1.0])), before]
        );
        super::sees_its_page(-911);
        assert_eq!(TRIMS.load(SeqCst), 2);
        assert_eq!(super::under(-911)[1], None);
        // Back before the new page was seen: nothing is owed.
        super::set(-911, Some(911));
        trim(72);
        super::set(-911, Some(912));
        super::watch(-911, None);
        assert_eq!(
            TRIMS.load(SeqCst),
            2,
            "a page on screen again is not trimmed"
        );
        for token in [911, 912, -911] {
            super::gone(token);
        }
    }

    #[cfg(feature = "gpu")]
    #[test]
    fn an_overlay_follows_its_page_while_its_glass_looks_at_it() {
        use std::sync::atomic::{AtomicU32, Ordering};
        let drawn = std::sync::Arc::new(AtomicU32::new(0));
        let redraw = || {
            let drawn = drawn.clone();
            Some(std::sync::Arc::new(move || {
                drawn.fetch_add(1, Ordering::Relaxed);
            }) as super::Redraw)
        };
        super::presents(902, 17);
        super::presents(903, 18);
        super::set(-902, Some(902));
        super::watch(-902, redraw());
        super::shown(18);
        assert_eq!(drawn.load(Ordering::Relaxed), 0, "another page");
        super::shown(17);
        super::place(-902, [0.0, 0.1, 1.0, 0.9]);
        super::place(-902, [0.0, 0.1, 1.0, 0.9]);
        assert_eq!(drawn.load(Ordering::Relaxed), 2, "a frame, then a move");
        super::watch(-902, None);
        super::shown(17);
        super::watch(-902, redraw());
        super::set(-902, Some(903));
        super::set(-902, Some(903));
        assert_eq!(drawn.load(Ordering::Relaxed), 3, "a page already drawn");
        super::set(-902, None);
        assert_eq!(drawn.load(Ordering::Relaxed), 4);
        super::shown(17);
        super::shown(18);
        assert_eq!(drawn.load(Ordering::Relaxed), 4);
        for token in [902, 903, -902] {
            super::gone(token);
        }
    }
}
