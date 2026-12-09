//! A list `anchor` with a `durationMs` scrolls there natively: the host steps the region each
//! refresh, and the View runs only when the window shifts. Input on the region ends it.
use super::Inner;
use crate::platform::PlatformAdapter;
use std::sync::Arc;
use std::time::Duration;

/// The step between host-driven motion frames on a 60 Hz display, and on any display whose
/// refresh the platform does not report.
const STEP: Duration = Duration::from_millis(16);
/// The shortest step: a 120 Hz refresh.
const MIN_STEP: Duration = Duration::from_millis(8);

impl<A: PlatformAdapter> Inner<A> {
    /// After a frame presented: start the glides it began.
    pub(super) fn glide_later(self: &Arc<Self>) {
        let started = self.main().interaction.take_started_glides();
        if started.is_empty() {
            return;
        }
        let jump = self.reduced_motion();
        for id in started {
            self.glide_step(id, jump);
        }
    }

    fn glide_step(self: &Arc<Self>, id: String, jump: bool) {
        let now = self.adapter.now();
        let Some(done) = self.main().interaction.glide_step(&id, now, jump) else {
            return;
        };
        self.deliver(vec![crate::interaction::view::Effect::Redraw]);
        if !done {
            let inner = self.clone();
            self.adapter.post_after(
                self.motion_step(),
                Box::new(move || inner.glide_step(id, jump)),
            );
        }
    }

    /// How often a spring or glide the host drives steps: each refresh of a display the
    /// platform reports faster than 60 Hz, else every 16 ms. A measured interval never
    /// shortens it: a burst of close frames would flood the main thread with steps.
    pub(super) fn motion_step(&self) -> Duration {
        match self.main().reported_refresh {
            Some(refresh) if refresh < Duration::from_millis(15) => refresh.max(MIN_STEP),
            _ => STEP,
        }
    }
}
