//! Choices about the first window that need no window.

/// `DWM_CLOAKED_SHELL`: Windows hid the window, which is on another virtual desktop.
const CLOAKED_BY_SHELL: u32 = 2;

/// Whether a cloak means that the user has gone elsewhere. `reasons` are the `DWMWA_CLOAKED`
/// values of a window and of its owners, from the window up. The app cloaks a window that is
/// about to be seen, whose pages have to draw as on screen; an inherited cloak has the owner's
/// reason.
pub(super) fn cloak_hides(reasons: &[u32]) -> bool {
    reasons.iter().any(|reason| reason & CLOAKED_BY_SHELL != 0)
}

/// The page the first window waits for, and the ones that failed before the window waited: a
/// page is told of its failure on its own thread, before or after it is presented.
#[cfg(any(feature = "runtime", test))]
pub(super) struct Awaited {
    page: Option<String>,
    failed: Vec<String>,
}

#[cfg(any(feature = "runtime", test))]
impl Awaited {
    pub(super) const fn new() -> Self {
        Self {
            page: None,
            failed: Vec::new(),
        }
    }

    /// The window waits for `page` from now on; true when that has failed already.
    pub(super) fn start(&mut self, page: &str) -> bool {
        self.page = Some(page.to_string());
        self.failed.iter().any(|failed| failed == page)
    }

    /// `page` failed; true when the window waits for it.
    pub(super) fn fail(&mut self, page: &str) -> bool {
        if !self.failed.iter().any(|failed| failed == page) {
            self.failed.push(page.to_string());
        }
        self.page.as_deref() == Some(page)
    }
}

#[cfg(any(feature = "runtime", test))]
pub(super) fn launch_hosts(
    mut held: Vec<isize>,
    primary: impl FnOnce() -> Option<isize>,
    popover: isize,
) -> Vec<isize> {
    if held.is_empty() {
        held.extend(primary());
    }
    held.retain(|host| *host != popover);
    held
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launch_never_reveals_the_popover_even_as_primary() {
        assert!(launch_hosts(vec![], || Some(7), 7).is_empty());
        assert_eq!(launch_hosts(vec![7, 9], || None, 7), [9]);
        assert_eq!(launch_hosts(vec![], || Some(9), 7), [9]);
    }

    const BY_APP: u32 = 1;
    const BY_SHELL: u32 = 2;
    const INHERITED: u32 = 4;

    #[test]
    fn a_page_goes_on_while_the_app_keeps_its_window_out_of_sight() {
        assert!(!cloak_hides(&[0]));
        assert!(!cloak_hides(&[BY_APP]));
        assert!(!cloak_hides(&[INHERITED, BY_APP]));
        assert!(!cloak_hides(&[BY_APP | INHERITED, BY_APP]));
    }

    #[test]
    fn a_page_on_another_desktop_is_hidden() {
        assert!(cloak_hides(&[BY_SHELL]));
        assert!(cloak_hides(&[INHERITED, BY_SHELL]));
        assert!(cloak_hides(&[BY_APP | BY_SHELL]));
        assert!(cloak_hides(&[INHERITED, BY_APP | BY_SHELL]));
    }

    #[test]
    fn a_page_that_fails_while_the_window_waits_for_it_ends_the_wait() {
        let mut awaited = Awaited::new();
        assert!(!awaited.start("home"));
        assert!(awaited.fail("home"));
    }

    #[test]
    fn a_page_that_failed_before_the_window_waited_ends_the_wait_too() {
        let mut awaited = Awaited::new();
        assert!(!awaited.fail("home"));
        assert!(awaited.start("home"));
    }

    #[test]
    fn a_page_the_window_does_not_wait_for_may_fail() {
        let mut awaited = Awaited::new();
        assert!(!awaited.start("home"));
        assert!(!awaited.fail("cover"));
        // Home went on to another page before it drew.
        assert!(!awaited.start("next"));
        assert!(!awaited.fail("home"));
        assert!(awaited.fail("next"));
    }
}
