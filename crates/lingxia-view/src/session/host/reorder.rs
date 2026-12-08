//! A lifted, dropped or returning `onReorder` child: the host steps it each refresh, moving
//! the edge scroll and easing its siblings, until the View's new order arrives or it is back.
use super::Inner;
use crate::platform::PlatformAdapter;
use std::sync::Arc;

impl<A: PlatformAdapter> Inner<A> {
    /// After input or a frame: start stepping a reorder that began.
    pub(super) fn reorder_later(self: &Arc<Self>) {
        {
            let mut main = self.main();
            if main.reorder_stepping || !main.interaction.reordering() {
                return;
            }
            main.reorder_stepping = true;
        }
        let jump = self.reduced_motion();
        self.reorder_step(jump);
    }

    fn reorder_step(self: &Arc<Self>, jump: bool) {
        let now = self.adapter.now();
        let (effects, more) = {
            let mut main = self.main();
            let (effects, more) = main.interaction.reorder_step(now, jump);
            main.reorder_stepping = more;
            (effects, more)
        };
        if !effects.is_empty() {
            self.deliver(effects);
        }
        if more {
            let inner = self.clone();
            self.adapter.post_after(
                self.motion_step(),
                Box::new(move || inner.reorder_step(jump)),
            );
        }
    }
}
