//! A selection end held at a scroll's edge: the host steps the scroll each refresh while the
//! end stays there, and the selection follows the text that scrolls under it.
use super::Inner;
use crate::platform::PlatformAdapter;
use std::sync::Arc;

impl<A: PlatformAdapter> Inner<A> {
    /// After input or a frame: start stepping an edge scroll a held end began.
    pub(super) fn select_scroll_later(self: &Arc<Self>) {
        {
            let mut main = self.main();
            if main.select_scroll_stepping || !main.interaction.selection_scrolling() {
                return;
            }
            main.select_scroll_stepping = true;
        }
        self.select_scroll_step();
    }

    fn select_scroll_step(self: &Arc<Self>) {
        let now = self.adapter.now();
        let (effects, more) = {
            let mut main = self.main();
            let (effects, more) = main.interaction.selection_scroll_step(now);
            main.select_scroll_stepping = more;
            (effects, more)
        };
        if !effects.is_empty() {
            self.deliver(effects);
        }
        if more {
            let inner = self.clone();
            self.adapter.post_after(
                self.motion_step(),
                Box::new(move || inner.select_scroll_step()),
            );
        }
    }
}
