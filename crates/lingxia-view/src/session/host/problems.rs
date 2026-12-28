//! The dev session's build-problems banner takes presses: one copies the whole report, every
//! diagnostic uncut, and the banner says so for a moment. The page never sees them.
use super::Inner;
use crate::interaction::view::{AccessibilityAction, Pointer, PointerPhase};
use crate::platform::PlatformAdapter;
use std::sync::Arc;
use std::time::Duration;

/// How long the banner shows that the copy took.
pub(super) const COPIED_FOR: Duration = Duration::from_secs(2);

impl<A: PlatformAdapter> Inner<A> {
    /// Whether `event` belongs to the banner: a press on it, and the rest of that press.
    pub(super) fn problems_pointer(self: &Arc<Self>, event: &Pointer) -> bool {
        let report = {
            let mut main = self.main();
            if main.banner_press {
                if matches!(event.phase, PointerPhase::Up | PointerPhase::Cancel) {
                    main.banner_press = false;
                }
                return true;
            }
            if event.phase != PointerPhase::Down {
                return false;
            }
            let Some(frame) = main.interaction.frame() else {
                return false;
            };
            let Some(banner) = frame.problems.clone() else {
                return false;
            };
            let scale = if frame.scale > 0.0 { frame.scale } else { 1.0 };
            if !banner.contains([event.x / scale, event.y / scale]) {
                return false;
            }
            main.banner_press = true;
            banner.report.clone()
        };
        self.copy_problems(&report);
        true
    }

    /// The banner's node: activating or copying it copies the report.
    pub(super) fn problems_action(self: &Arc<Self>, action: &AccessibilityAction) -> bool {
        if !matches!(
            action,
            AccessibilityAction::Click | AccessibilityAction::Copy
        ) {
            return false;
        }
        let report = {
            let main = self.main();
            main.interaction
                .frame()
                .and_then(|frame| frame.problems.as_ref().map(|banner| banner.report.clone()))
        };
        match report {
            Some(report) => {
                self.copy_problems(&report);
                true
            }
            None => false,
        }
    }

    fn copy_problems(self: &Arc<Self>, report: &str) {
        self.copy_out(report.to_owned(), |inner, done| {
            if done {
                inner.problems_copied();
            }
        });
    }

    fn problems_copied(self: &Arc<Self>) {
        {
            let mut main = self.main();
            main.problems_copied_at = Some(self.adapter.now());
            main.dirty = true;
        }
        self.schedule();
        // The confirmation goes back to the hint once its moment is over.
        let page = self.lifecycle.page();
        self.after(COPIED_FOR, move |inner| {
            if !inner.lifecycle.is_current_page(page) {
                return;
            }
            {
                let mut main = inner.main();
                if main.disposed {
                    return;
                }
                main.dirty = true;
            }
            inner.schedule();
        });
    }
}
