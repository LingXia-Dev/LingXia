//! `scroll-snap-type` regions settle on a snap point once input stops: after a finger, a wheel
//! or a platform fling goes quiet, a critically damped spring carries the region to its nearest
//! point. A new movement cancels it.
use super::Inner;
use crate::platform::PlatformAdapter;
use crate::session::lifecycle::PageTicket;
use std::sync::Arc;
use std::time::Duration;

/// Quiet time after the last movement before a region settles; covers a fling's last steps.
const IDLE: Duration = Duration::from_millis(120);
/// The spring's perceptual duration.
const SPRING: Duration = Duration::from_millis(350);

fn spring() -> crate::animation::spring::Spring {
    crate::animation::spring::Spring::new(SPRING, 0.0).expect("a valid spring")
}

#[derive(Default)]
pub(super) struct Snaps {
    /// Bumped by every movement; a settle or its animation stops once it no longer matches.
    serial: u64,
    /// Bumped by every frame that leaves `onVisibleChange` unsettled; the same, for its report.
    visible_serial: u64,
    pending: std::collections::BTreeSet<String>,
}

impl<A: PlatformAdapter> Inner<A> {
    /// After input moved regions: settle the snapping ones once it goes quiet.
    pub(super) fn snap_later(self: &Arc<Self>) {
        let serial = {
            let mut main = self.main();
            let moved = main.interaction.take_moved_snaps();
            if moved.is_empty() {
                return;
            }
            main.snaps.pending.extend(moved);
            main.snaps.serial += 1;
            main.snaps.serial
        };
        let inner = self.clone();
        self.adapter
            .post_after(IDLE, Box::new(move || inner.settle_snaps(serial)));
    }

    /// After a frame moved visible children short of a report: tell them exactly once quiet.
    pub(super) fn settle_visible_later(self: &Arc<Self>, page: PageTicket) {
        let serial = {
            let mut main = self.main();
            main.snaps.visible_serial += 1;
            main.snaps.visible_serial
        };
        let inner = self.clone();
        self.adapter
            .post_after(IDLE, Box::new(move || inner.settle_visible(page, serial)));
    }

    fn settle_visible(self: &Arc<Self>, page: PageTicket, serial: u64) {
        {
            let main = self.main();
            if main.snaps.visible_serial != serial {
                return;
            }
            if main.interaction.holding_scroll() {
                drop(main);
                let inner = self.clone();
                self.adapter
                    .post_after(IDLE, Box::new(move || inner.settle_visible(page, serial)));
                return;
            }
        }
        self.activate(page, false, Box::new(|session| session.settle_visibility()));
    }

    fn settle_snaps(self: &Arc<Self>, serial: u64) {
        let reduce = self.reduced_motion();
        let moves = {
            let mut main = self.main();
            if main.snaps.serial != serial {
                return;
            }
            // A finger still down holds the region where it is.
            if main.interaction.holding_scroll() {
                drop(main);
                let inner = self.clone();
                self.adapter
                    .post_after(IDLE, Box::new(move || inner.settle_snaps(serial)));
                return;
            }
            let pending = std::mem::take(&mut main.snaps.pending);
            let mut resting = Vec::new();
            let moves = pending
                .into_iter()
                .filter_map(|id| {
                    let Some(to) = main.interaction.scroll().snap_target(&id) else {
                        resting.push(id);
                        return None;
                    };
                    Some((id.clone(), main.interaction.scroll().offset(&id), to))
                })
                .collect::<Vec<_>>();
            let effects: Vec<_> = resting
                .iter()
                .flat_map(|id| main.interaction.snap_settled(id))
                .collect();
            drop(main);
            self.deliver(effects);
            moves
        };
        if !moves.is_empty() {
            let started = (!reduce).then(|| self.adapter.now());
            self.snap_step(serial, moves, started);
        }
    }

    /// `started` is when the settle began; `None` lands it at once.
    fn snap_step(
        self: &Arc<Self>,
        serial: u64,
        moves: Vec<(String, f32, f32)>,
        started: Option<Duration>,
    ) {
        let spring = spring();
        // Sampled at the time elapsed, so a late step catches up rather than slowing the settle.
        let t = started.map_or(f64::INFINITY, |started| {
            self.adapter.now().saturating_sub(started).as_secs_f64()
        });
        let done = moves
            .iter()
            .all(|(_, from, to)| t >= spring.settle(f64::from(from - to), 0.0, 2.0));
        {
            let mut main = self.main();
            if main.snaps.serial != serial {
                return;
            }
            for (id, from, to) in &moves {
                let at = if done {
                    *to
                } else {
                    spring.at(f64::from(*from), f64::from(*to), 0.0, t).0 as f32
                };
                main.interaction.set_scroll_offset(id, at);
            }
        }
        let mut effects = vec![crate::interaction::view::Effect::Redraw];
        if done {
            let mut main = self.main();
            for (id, _, _) in &moves {
                effects.extend(main.interaction.snap_settled(id));
            }
        }
        self.deliver(effects);
        if !done {
            let inner = self.clone();
            self.adapter.post_after(
                self.motion_step(),
                Box::new(move || inner.snap_step(serial, moves, started)),
            );
        }
    }
}
