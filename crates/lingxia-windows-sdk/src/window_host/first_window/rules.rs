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

#[cfg(test)]
mod tests {
    use super::*;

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
}
