//! When a page being shown replaces the one on screen. The outgoing page stays,
//! frozen, until the incoming one presents, fails or runs out of time; adapters
//! only execute [`crate::platform::HostEvents::revealed`].
use super::{Failure, Guard, Inner};
use crate::platform::PlatformAdapter;
use std::sync::Arc;
use std::time::Duration;

/// A returning page whose surface still holds a frame is shown stale after this,
/// never left under the previous page.
pub const REVEAL_DEADLINE: Duration = Duration::from_millis(300);
/// A first visit waits for its first frame; this only catches one that never comes.
pub const FIRST_FRAME_WATCHDOG: Duration = Duration::from_secs(2);
/// A first visit whose frames are busy (`aria-busy` on the page root, a skeleton) waits this
/// long, from the reveal, for one that is not: a page whose data comes fast opens on its
/// content, as a WebView page opens on its loaded document, not on a skeleton for a moment.
pub const BUSY_HOLD: Duration = Duration::from_millis(500);
/// A page shown with nothing of its own on screen for longer than this is reported blank
/// ([`crate::platform::HostEvents::blank_shown`]).
pub const BLANK_TOLERANCE: Duration = Duration::from_millis(50);

#[derive(Debug, Default)]
pub(super) struct Reveal {
    /// The deadline of the pending reveal, if one waits.
    pending: Option<Duration>,
    /// Bumped to revoke a pending deadline.
    epoch: u64,
    /// When a pending first visit began, while busy frames may still be held back.
    first_visit: Option<Duration>,
    /// A busy first frame was held: its deadline is set.
    busy_held: bool,
    ever_presented: bool,
    /// Revealed without a current frame; showing the surface waits for one.
    holding: bool,
    window_hidden: bool,
    /// Hidden only by other windows: the surface stays live, so frames keep their pace.
    window_covered: bool,
    /// Covered, yet something still reads the page: looping animations run on.
    window_watched: bool,
    /// The surface went away; one coming back means the window shows again.
    surface_lost: bool,
    deadlines: u64,
    watchdogs: u64,
    /// Why and when (since the platform clock's origin) the page was last revealed.
    last: Option<(&'static str, Duration)>,
    /// Since when the host shows its snapshot of the last frame over the surface.
    cover: Option<Duration>,
    covers: u64,
    /// How long the last cover stayed up.
    cover_ms: Option<u64>,
    /// Since when the page has been shown with no frame of its own on screen.
    blank_since: Option<Duration>,
    blanks: u64,
    last_blank_ms: Option<u64>,
}

impl Reveal {
    /// Drops the pending wait, so its deadline finds nothing to do.
    pub(super) fn cancel(&mut self) {
        self.pending = None;
        self.first_visit = None;
    }

    /// `{deadlines, watchdogs, windowCovered, covers, snapshotShown, lastCoverMs, blanks,
    /// lastBlankMs, lastReveal: {reason, atMs}}`, times since `opened`.
    pub(super) fn metrics(&self, opened: Duration) -> serde_json::Value {
        serde_json::json!({
            "deadlines": self.deadlines,
            "watchdogs": self.watchdogs,
            "windowCovered": self.window_covered,
            "covers": self.covers,
            "snapshotShown": self.cover.is_some(),
            "lastCoverMs": self.cover_ms,
            "blanks": self.blanks,
            "lastBlankMs": self.last_blank_ms,
            "lastReveal": self.last.map(|(reason, at)| serde_json::json!({
                "reason": reason,
                "atMs": at.saturating_sub(opened).as_millis() as u64,
            })),
        })
    }
}

impl<A: PlatformAdapter> Inner<A> {
    pub(super) fn begin_reveal(self: &Arc<Self>, surface_holds_frame: bool) {
        let at = self.adapter.now();
        self.main().telemetry.stats.reveal_started(at);
        if self.frame_is_current() {
            {
                let mut main = self.main();
                main.reveal.pending = None;
                main.telemetry.stats.reveal_current(at);
            }
            return self.finish_reveal(false, "current");
        }
        // No frame is coming to a page its recovery panel covers: the panel is what shows.
        if self
            .main()
            .failure
            .as_ref()
            .is_some_and(Failure::covers_page)
        {
            self.main().reveal.pending = None;
            return self.finish_reveal(false, "failure");
        }
        let (epoch, delay) = {
            let mut main = self.main();
            let reveal = &mut main.reveal;
            // Only a surface that still holds this page's frame can be shown stale.
            let delay = if reveal.ever_presented && surface_holds_frame {
                REVEAL_DEADLINE
            } else {
                FIRST_FRAME_WATCHDOG
            };
            reveal.epoch += 1;
            reveal.pending = Some(delay);
            reveal.first_visit = (!reveal.ever_presented).then_some(at);
            reveal.busy_held = false;
            (reveal.epoch, delay)
        };
        self.reveal_after(epoch, delay);
        // Still hidden behind the outgoing page: nothing else asks for its first frame.
        self.main().dirty = true;
        self.schedule();
    }

    fn reveal_after(self: &Arc<Self>, epoch: u64, delay: Duration) {
        self.after(delay, move |host| host.reveal_deadline(epoch));
    }

    fn reveal_deadline(self: &Arc<Self>, epoch: u64) {
        let (delay, hidden) = {
            let main = self.main();
            let Some(delay) = main.reveal.pending.filter(|_| main.reveal.epoch == epoch) else {
                return;
            };
            (delay, main.reveal.window_hidden)
        };
        // A stopped window renders nothing; the wait resumes with it.
        if hidden {
            return self.reveal_after(epoch, delay);
        }
        let hold = !self.frame_is_current();
        let deadline = delay == REVEAL_DEADLINE;
        {
            let mut main = self.main();
            main.reveal.pending = None;
            if deadline {
                main.reveal.deadlines += 1;
            } else {
                main.reveal.watchdogs += 1;
                // The outgoing page goes and this one has nothing to show: the user sees blank.
                if hold && !self.adapter.holds_outgoing() {
                    main.reveal.blank_since = Some(self.adapter.now());
                }
            }
        }
        self.adapter.warn(&if deadline {
            format!("reveal deadline: shown before a current frame (stale={hold})")
        } else {
            "first-frame watchdog: page never presented".to_owned()
        });
        self.finish_reveal(hold, if deadline { "deadline" } else { "watchdog" });
    }

    fn finish_reveal(self: &Arc<Self>, hold: bool, reason: &'static str) {
        let at = self.adapter.now();
        {
            let mut main = self.main();
            main.reveal.first_visit = None;
            main.reveal.holding = hold;
            main.reveal.last = Some((reason, at));
        }
        self.adapter.revealed(hold);
    }

    /// A stopped window (app in the background, screen locked) completes frames without
    /// presenting them (a drawable for it may never come back), parks its animations and
    /// waits for the platform's frame requests; it redraws when it shows again.
    pub(super) fn window_visible(self: &Arc<Self>, visible: bool) {
        self.set_window(!visible, false);
        if !visible {
            self.pause_sensors();
        }
    }

    /// A window other windows cover still has a live surface: its frames tick at the refresh
    /// interval and prepare into its target (for readback/capture) without acquiring a drawable,
    /// finite animations run to completion and looping keyframe ones park.
    pub(super) fn window_covered(self: &Arc<Self>, covered: bool, watched: bool) {
        self.main().reveal.window_watched = watched;
        self.set_window(covered, covered);
    }

    fn set_window(self: &Arc<Self>, hidden: bool, covered: bool) {
        let at = self.adapter.now();
        let (changed, was_covered, parks) = {
            let mut main = self.main();
            let reveal = &mut main.reveal;
            let changed = reveal.window_hidden != hidden || reveal.window_covered != covered;
            let was_covered = reveal.window_covered;
            reveal.window_hidden = hidden;
            reveal.window_covered = covered;
            let parks = covered && !reveal.window_watched;
            if changed {
                main.window_changed_at = Some(at);
            }
            (changed, was_covered, parks)
        };
        if !changed {
            return;
        }
        if covered != was_covered {
            self.work(
                Guard::Page(self.lifecycle.page()),
                move |_, session| {
                    session.set_animation_covered(parks);
                    Ok(())
                },
                |_, _| {},
            );
        }
        if !hidden {
            // Frames completed while hidden never reached the screen.
            let visible = {
                let mut main = self.main();
                main.dirty = true;
                main.visible
            };
            self.hide_videos(!visible);
            self.request_frame();
            self.schedule();
        } else if !covered {
            // The surface may go with the window: videos pause and keep their place.
            self.hide_videos(true);
            self.park_animations();
        }
    }

    pub(super) fn window_hidden(&self) -> bool {
        self.main().reveal.window_hidden
    }

    /// Frames complete without presenting: the window is stopped or covered by other windows,
    /// so acquiring a drawable could stall (1 s timeout on an occluded macOS `CAMetalLayer`).
    /// Readback still serves the newest prepared frame, and showing the window again presents.
    pub(super) fn presents_held(&self) -> bool {
        self.main().reveal.window_hidden
    }

    /// Nobody sees or reads the page: its countdowns hold.
    pub(super) fn window_unwatched(&self) -> bool {
        let reveal = &self.main().reveal;
        reveal.window_hidden && !(reveal.window_covered && reveal.window_watched)
    }

    pub(super) fn note_surface_lost(&self) {
        self.main().reveal.surface_lost = true;
    }

    /// A stop whose start never arrived ends with a returning surface, rather than hiding the
    /// page's videos and holding its presents for good.
    pub(super) fn surface_returned(self: &Arc<Self>) {
        let restart = {
            let mut main = self.main();
            std::mem::take(&mut main.reveal.surface_lost)
                && main.reveal.window_hidden
                && !main.reveal.window_covered
        };
        if restart {
            log::info!(target: "lingxia_view", "window start inferred from a returning surface");
            self.window_visible(true);
        }
    }

    /// Stopped, not merely covered: a covered window's videos keep playing.
    pub(super) fn window_stopped(&self) -> bool {
        let main = self.main();
        main.reveal.window_hidden && !main.reveal.window_covered
    }

    /// Hidden by other windows only: frames keep their pace and count.
    pub(super) fn paced_hidden(&self) -> bool {
        self.main().reveal.window_covered
    }

    /// A frame reached the screen: a waiting or held reveal completes, unless it is a first
    /// visit's busy frame within [`BUSY_HOLD`].
    pub(super) fn revealed_by_frame(self: &Arc<Self>, busy: bool) {
        let now = self.adapter.now();
        self.end_blank(now);
        let busy_wait = {
            let mut main = self.main();
            let reveal = &mut main.reveal;
            let until = reveal
                .first_visit
                .filter(|_| busy && reveal.pending.is_some())
                .map(|began| began + BUSY_HOLD)
                .filter(|until| now < *until);
            until.map(|until| {
                reveal.ever_presented = true;
                let first = !std::mem::replace(&mut reveal.busy_held, true);
                (first, reveal.epoch, until - now)
            })
        };
        if let Some((first, epoch, left)) = busy_wait {
            if first {
                self.after(left, move |host| host.busy_deadline(epoch));
            }
            return;
        }
        let waiting = {
            let mut main = self.main();
            let reveal = &mut main.reveal;
            reveal.ever_presented = true;
            let waiting = reveal.pending.take().is_some() || reveal.holding;
            reveal.holding = false;
            waiting
        };
        if waiting {
            self.finish_reveal(false, "frame");
        }
    }

    /// A first visit still busy at [`BUSY_HOLD`] is shown on its busy frame.
    fn busy_deadline(self: &Arc<Self>, epoch: u64) {
        {
            let mut main = self.main();
            let reveal = &mut main.reveal;
            if reveal.epoch != epoch || reveal.pending.take().is_none() {
                return;
            }
        }
        self.finish_reveal(false, "busy");
    }

    /// The host shows its snapshot of the page's last frame over the surface, which may hold
    /// nothing: the next frame shown at the current size takes its place.
    pub(super) fn cover(self: &Arc<Self>) {
        let at = self.adapter.now();
        {
            let mut main = self.main();
            main.reveal.cover = Some(at);
            main.reveal.covers += 1;
        }
        log::debug!(target: "lingxia_view", "cover");
        self.schedule();
    }

    /// A frame of `width`×`height` reached the screen: a cover comes off if that is the
    /// current size.
    pub(super) fn uncover_by_frame(self: &Arc<Self>, width: u16, height: u16) {
        let Some(mut current) = self.adapter.environment() else {
            return;
        };
        if (current.width, current.height) != (width, height) {
            return;
        }
        // A frame from before an appearance change does not lift a cover put up for it.
        {
            let main = self.main();
            main.host_environment.complete(&mut current);
            let shown = main.presented_environment.as_ref();
            if shown.is_some_and(|shown| {
                !super::environment::same_appearance(&shown.value, &current.value)
            }) {
                return;
            }
        }
        let at = self.adapter.now();
        let Some(since) = self.main().reveal.cover.take() else {
            return;
        };
        let ms = at.saturating_sub(since).as_millis() as u64;
        self.main().reveal.cover_ms = Some(ms);
        log::debug!(target: "lingxia_view", "uncover {width}x{height} after {ms} ms");
        self.adapter.uncover();
    }

    /// A page shown blank got content, failed or left: one that stayed blank past
    /// [`BLANK_TOLERANCE`] is reported.
    pub(super) fn end_blank(&self, now: Duration) {
        let blank = {
            let mut main = self.main();
            let reveal = &mut main.reveal;
            let Some(since) = reveal.blank_since.take() else {
                return;
            };
            let blank = now.saturating_sub(since);
            if blank <= BLANK_TOLERANCE {
                return;
            }
            reveal.blanks += 1;
            reveal.last_blank_ms = Some(blank.as_millis() as u64);
            blank
        };
        self.adapter.warn(&format!(
            "page shown blank for {} ms before its first frame",
            blank.as_millis()
        ));
        self.adapter.blank_shown(blank);
    }

    /// Recovery chrome is shown at once.
    pub(super) fn revealed_by_failure(self: &Arc<Self>) {
        self.end_blank(self.adapter.now());
        if self.main().reveal.pending.take().is_some() {
            self.finish_reveal(false, "failure");
        }
    }
}

impl Reveal {
    pub(super) fn waiting(&self) -> bool {
        self.pending.is_some()
    }

    /// The page is shown with no frame of its own on screen.
    pub(super) fn blank(&self) -> bool {
        self.blank_since.is_some()
    }

    /// Frames this window completes count in the statistics: shown, or only covered.
    pub(super) fn counts_frames(&self) -> bool {
        !self.window_hidden || self.window_covered
    }
}
