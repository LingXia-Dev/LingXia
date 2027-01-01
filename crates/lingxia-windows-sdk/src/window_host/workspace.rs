//! Choices about the one workspace window, made without a window.

use std::time::Duration;

#[derive(Debug, PartialEq, Eq)]
pub(super) enum PagePlacement {
    Open(Option<i32>, Option<i32>),
    Keep,
    Recover,
}

pub(super) fn page_placement(
    presented: bool,
    on_screen: bool,
    width: Option<i32>,
    height: Option<i32>,
) -> PagePlacement {
    match (presented, on_screen) {
        (false, _) => PagePlacement::Open(width, height),
        (true, true) => PagePlacement::Keep,
        (true, false) => PagePlacement::Recover,
    }
}

/// Only the requested client extent is logical. The measured frame and work area are physical.
pub(super) fn outer_extent(requested: Option<i32>, scale: f64, outer: i32, content: u32) -> i32 {
    let Some(requested) = requested else {
        return outer.max(1);
    };
    let pixels = (f64::from(requested) * scale).round() as i32;
    pixels
        .max(1)
        .saturating_add((outer - content as i32).max(0))
}

pub(super) fn fit_window(size: (i32, i32), work: (i32, i32)) -> (i32, i32) {
    (
        size.0.clamp(1, work.0.max(1)),
        size.1.clamp(1, work.1.max(1)),
    )
}

pub(super) fn reveal_page(drawn: bool, elapsed: Duration) -> bool {
    drawn || elapsed >= Duration::from_millis(300)
}

/// A window a main could be shown in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Host<W> {
    pub(super) window: W,
    /// The user has it: on screen, or minimized to the taskbar.
    pub(super) shown: bool,
    /// A window of its own beside the workspace.
    pub(super) separate: bool,
}

/// The window a main is shown in. `candidate` is the one its page is registered with, often the
/// hidden parent the page was made in; shown, that would be a second workspace. So a candidate
/// the user does not have loses to the `workspace`, minimized and hidden included, and to any
/// other shell window that is `up`. The first window of a start finds neither.
pub(super) fn host_for<W: Copy>(
    candidate: Option<Host<W>>,
    workspace: Option<Host<W>>,
    up: Option<Host<W>>,
) -> Option<W> {
    let shared = |host: &Host<W>| !host.separate;
    let workspace = workspace.filter(shared);
    let up = up.filter(shared);
    candidate
        .filter(|host| host.shown)
        .or(workspace.filter(|host| host.shown))
        .or(up)
        .or(workspace)
        .or(candidate)
        .map(|host| host.window)
}

// The page's original parent can belong to the tray even after the page becomes a main.
pub(super) fn main_window(
    workspace: Option<isize>,
    parent: isize,
    popover: isize,
) -> Option<isize> {
    workspace
        .filter(|window| *window != popover)
        .or_else(|| (parent != popover).then_some(parent))
}

pub(super) fn outlives_page(window: isize, primary: Option<isize>, popover: isize) -> bool {
    Some(window) == primary || popover != 0 && window == popover
}

/// Whether a window the user `put_away`, minimized or closed to the tray, stays there when
/// something is shown in it: it comes back by itself only for the app the user is in.
pub(super) fn stays_away(put_away: bool, app_in_front: bool) -> bool {
    put_away && !app_in_front
}

/// Whether the window comes in front for something the app opened that is no answer to the user:
/// in the app the user is in, else only a window that is up, and not while a dev session drives it.
#[cfg(any(feature = "components", test))]
pub(super) fn open_comes_forward(put_away: bool, app_in_front: bool, driven: bool) -> bool {
    !stays_away(put_away, app_in_front) && (app_in_front || !driven)
}

/// Whether the window comes in front for what leaves its main area as it is, a float, a cover or
/// the lxapp it shows already, and for what is shown there without asking for the front. Only as
/// the answer to the user, or in the app the user is in: what the app opens by itself never takes
/// the keyboard from another program.
pub(super) fn follows_the_user(answers: bool, app_in_front: bool) -> bool {
    answers || app_in_front
}

/// Whether an open may answer an act of the user `since` then: the time a click in a browser tab
/// has too, and long enough for an lxapp that has to start first.
pub(super) fn is_fresh(since: std::time::Duration) -> bool {
    since < std::time::Duration::from_secs(10)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_first_present_uses_the_page_size_hint() {
        let place =
            |presented, on_screen| page_placement(presented, on_screen, Some(1000), Some(620));
        assert_eq!(
            place(false, true),
            PagePlacement::Open(Some(1000), Some(620))
        );
        assert_eq!(place(true, true), PagePlacement::Keep);
        assert_eq!(place(true, false), PagePlacement::Recover);
        assert_eq!(page_placement(true, true, None, None), PagePlacement::Keep);
    }

    #[test]
    fn a_page_window_fits_its_frame_inside_the_work_area_on_every_open() {
        let work = (2560, 1040);
        for (width, height) in [(480, 630), (1632, 857), (1702, 1106), (1702, 1040)] {
            let size = (
                outer_extent(Some(1120), 1.5, width, (width - 22) as u32),
                outer_extent(Some(760), 1.5, height, (height - 58) as u32),
            );
            assert_eq!(fit_window(size, work), (1702, 1040));
        }
        assert_eq!(outer_extent(None, 1.5, 857, 799), 857);
        assert_eq!(outer_extent(Some(1120), 1.5, 480, 480), 1680);
    }

    #[test]
    fn a_page_window_waits_for_a_frame_only_until_its_deadline() {
        assert!(reveal_page(true, Duration::ZERO));
        assert!(!reveal_page(false, Duration::from_millis(299)));
        assert!(reveal_page(false, Duration::from_millis(300)));
    }

    fn host(window: &str, shown: bool) -> Option<Host<&str>> {
        Some(Host {
            window,
            shown,
            separate: false,
        })
    }

    fn separate(window: &str, shown: bool) -> Option<Host<&str>> {
        Some(Host {
            window,
            shown,
            separate: true,
        })
    }

    #[test]
    fn another_lxapp_opens_in_the_window_of_the_first_one() {
        let parent = host("the page's own", false);
        for minimized_or_on_screen in [true, false] {
            // Closed to the tray, the workspace is not shown and nothing else is up.
            let workspace = host("workspace", minimized_or_on_screen);
            assert_eq!(host_for(parent, workspace, None), Some("workspace"));
        }
    }

    #[test]
    fn a_main_taking_over_a_tray_page_gets_a_workspace() {
        let tray = 1;
        let workspace = 2;
        assert_eq!(main_window(None, tray, tray), None);
        assert_eq!(main_window(Some(tray), tray, tray), None);
        assert_eq!(main_window(Some(workspace), tray, tray), Some(workspace));
        assert_eq!(main_window(Some(tray), 3, tray), Some(3));
    }

    #[test]
    fn a_redirect_keeps_both_hosts_and_releases_the_spare_parent() {
        let tray = 1;
        let workspace = 2;
        let parents = [tray, workspace, 3];
        let remaining = parents
            .into_iter()
            .filter(|w| outlives_page(*w, Some(workspace), tray))
            .collect::<Vec<_>>();
        assert_eq!(remaining, [tray, workspace]);
    }

    #[test]
    fn the_first_window_is_the_pages_own() {
        let parent = host("the page's own", false);
        assert_eq!(host_for(parent, None, None), Some("the page's own"));
        assert_eq!(host_for(parent, parent, None), Some("the page's own"));
    }

    #[test]
    fn a_window_of_its_own_keeps_its_page_and_takes_no_other() {
        let parent = host("the page's own", false);
        let workspace = host("workspace", true);
        assert_eq!(
            host_for(separate("a window", true), workspace, workspace),
            Some("a window")
        );
        let frame = separate("a simulator", true);
        assert_eq!(host_for(parent, frame, frame), Some("the page's own"));
    }

    #[test]
    fn a_shell_window_on_screen_goes_before_one_in_the_tray() {
        let parent = host("the page's own", false);
        let tray = host("in the tray", false);
        assert_eq!(host_for(parent, tray, host("up", true)), Some("up"));
    }

    #[test]
    fn a_window_that_was_put_away_comes_back_only_for_the_app_in_front() {
        assert!(stays_away(true, false));
        assert!(!stays_away(true, true));
        assert!(!stays_away(false, false));
    }

    #[test]
    fn a_float_or_an_lxapp_opened_again_stays_behind_another_program() {
        assert!(!follows_the_user(false, false));
        assert!(follows_the_user(true, false), "the tray was pressed");
        assert!(follows_the_user(false, true));
    }

    #[test]
    fn what_the_app_opens_leaves_a_window_where_the_user_put_it() {
        assert!(!open_comes_forward(true, false, false));
        assert!(open_comes_forward(false, false, false));
        assert!(!open_comes_forward(false, false, true));
        assert!(open_comes_forward(true, true, true));
    }
}
