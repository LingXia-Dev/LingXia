//! Wakes a page's View worker when its audio has news: an ending, a decode, an interruption.
use super::{Guard, Inner};
use crate::platform::PlatformAdapter;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

impl<A: PlatformAdapter> Inner<A> {
    /// Worker, after a job: what the page's JS changed goes to the audio thread, and the page
    /// gets the wake its contexts call.
    pub(super) fn audio_after_job(self: &Arc<Self>, session: &mut crate::ViewSession) {
        session.flush_audio();
        if session.has_audio_wake() {
            return;
        }
        let (host, queued) = (Arc::downgrade(self), Arc::new(AtomicBool::new(false)));
        let page = self.lifecycle.page();
        session.set_audio_wake(Arc::new(move || {
            let Some(inner) = host.upgrade() else {
                return;
            };
            // One delivery at a time: news arriving meanwhile rides along.
            if queued.swap(true, Ordering::AcqRel) {
                return;
            }
            let (queued, poster) = (queued.clone(), inner.clone());
            poster.adapter.post(Box::new(move || {
                inner.work(
                    Guard::Page(page),
                    move |_, session| {
                        queued.store(false, Ordering::Release);
                        session.dispatch_audio()
                    },
                    |inner, result| match result {
                        Some(Ok(())) => {
                            inner.main().dirty = true;
                            inner.schedule();
                        }
                        Some(Err(error)) => inner.adapter.warn(&error),
                        None => {}
                    },
                );
            }));
        }));
    }
}
