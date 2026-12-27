//! What a cover changes for its host, decided apart from the windows: where a float lies, which
//! windows are behind, and who gets the keyboard back.

/// One of a host's floats. A host's floats are listed in opening order, which is their z-order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Float {
    pub(super) window: isize,
    pub(super) cover: bool,
    /// Not shown yet: it is behind nothing and nothing is behind it.
    pub(super) waiting: bool,
    /// A press beside it closes it.
    pub(super) dismiss: bool,
    /// It shows a web document native code owns.
    pub(super) document: bool,
    /// Nothing under its ground is reached.
    pub(super) modal: bool,
    /// Who had the keyboard when a cover opened; it may be a dialog, which is no float.
    pub(super) before: Option<isize>,
}

/// Whether a float opened now waits for its host: over one the user `put_away` it would stand
/// alone on the screen. A cover has nothing to cover before the host is up.
pub(super) fn waits(cover: bool, host_on_screen: bool, host_put_away: bool) -> bool {
    host_put_away || cover && !host_on_screen
}

fn top_cover(floats: &[Float]) -> Option<usize> {
    floats
        .iter()
        .rposition(|float| float.cover && !float.waiting)
}

pub(super) fn is_covered(floats: &[Float]) -> bool {
    top_cover(floats).is_some()
}

/// The topmost float with everything older out of reach: a cover, or a modal float over one.
fn top_hold(floats: &[Float]) -> Option<usize> {
    let cover = top_cover(floats)?;
    let modal = floats
        .iter()
        .rposition(|float| float.modal && !float.waiting);
    Some(modal.map_or(cover, |modal| modal.max(cover)))
}

/// Whether `window`, the host itself or a window over it, lies behind a cover, or behind a modal
/// float over one.
pub(super) fn is_behind(floats: &[Float], host: isize, window: isize) -> bool {
    top_hold(floats).is_some_and(|top| {
        window == host
            || floats[..top].iter().any(|float| float.window == window)
            || floats[..=top]
                .iter()
                .any(|float| float.cover && float.before == Some(window))
    })
}

/// Whether `window` is laid out over the host's whole window: a cover, and a float over one.
pub(super) fn spans_window(floats: &[Float], window: isize) -> bool {
    let Some(at) = floats.iter().position(|float| float.window == window) else {
        return false;
    };
    floats[at].cover || is_covered(&floats[..at])
}

/// The area `window` is laid out in: the host's whole window, else the aside `panel` it was
/// opened from, else the lxapp's `content`.
pub(super) fn area<R>(
    floats: &[Float],
    window: isize,
    whole: Option<R>,
    panel: Option<R>,
    content: Option<R>,
) -> Option<R> {
    if spans_window(floats, window) {
        whole
    } else {
        panel.or(content)
    }
}

/// The float on top of a covered host, which has the keyboard.
pub(super) fn front(floats: &[Float]) -> Option<isize> {
    let top = top_cover(floats)?;
    floats[top..]
        .iter()
        .rev()
        .find(|float| !float.waiting)
        .map(|float| float.window)
}

/// The float Escape closes when nothing in front had a use for it: the one in front, and only
/// when a press beside it closes it too or native code owns the document in it.
pub(super) fn closed_by_escape(floats: &[Float]) -> Option<isize> {
    let front = floats.iter().rfind(|float| !float.waiting)?;
    (front.dismiss || front.document).then_some(front.window)
}

/// Whether the page of the float `window` gets the keyboard as it opens: only in the window the
/// user is in, and not from a field in it that has the `focus` already.
pub(super) fn page_takes_keyboard(window: isize, foreground: isize, focus: Option<isize>) -> bool {
    foreground == window && focus.is_none_or(|focus| focus == window)
}

/// Who gets the keyboard once a float is out of `floats`: the window that had it `before`, when
/// it is still there to take it, else the topmost float, else the host.
pub(super) fn after_closing(floats: &[Float], host: isize, before: Option<isize>) -> isize {
    before
        .filter(|before| !is_behind(floats, host, *before))
        .or_else(|| {
            floats
                .iter()
                .rev()
                .find(|float| !float.waiting)
                .map(|float| float.window)
        })
        .unwrap_or(host)
}

/// A rectangle as `[left, top, right, bottom]`.
pub(super) type Edges = [i32; 4];

fn size(rect: Edges) -> [i32; 2] {
    [rect[2] - rect[0], rect[3] - rect[1]]
}

/// Where the host's `area` goes when a window over it that lies at `placed` was itself asked to
/// be at `asked`: along with a move, and to the new rectangle when it was sized.
pub(super) fn moved_area(area: Edges, placed: Edges, asked: Edges) -> Edges {
    if size(placed) != size(asked) {
        return asked;
    }
    std::array::from_fn(|edge| area[edge] + asked[edge] - placed[edge])
}

/// The rectangle that puts the client area of a host now at `host` from `area` to `wanted`.
pub(super) fn host_for_area(host: Edges, area: Edges, wanted: Edges) -> Edges {
    std::array::from_fn(|edge| host[edge] + wanted[edge] - area[edge])
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOST: isize = 1;

    fn float(window: isize) -> Float {
        Float {
            window,
            cover: false,
            waiting: false,
            dismiss: false,
            document: false,
            modal: false,
            before: None,
        }
    }

    fn cover(window: isize) -> Float {
        Float {
            cover: true,
            ..float(window)
        }
    }

    fn waiting(float: Float) -> Float {
        Float {
            waiting: true,
            ..float
        }
    }

    fn area_of(floats: &[Float], window: isize, panel: Option<&'static str>) -> &'static str {
        area(floats, window, Some("window"), panel, Some("content")).unwrap()
    }

    #[test]
    fn a_float_waits_for_a_window_the_user_put_away() {
        for cover in [false, true] {
            assert!(waits(cover, false, true));
            assert!(!waits(cover, true, false));
        }
        assert!(waits(true, false, false), "no window came up yet");
        assert!(!waits(false, false, false));
    }

    #[test]
    fn a_cover_and_what_opens_over_it_take_the_whole_window() {
        let floats = [float(2), cover(3), float(4)];
        assert_eq!(area_of(&floats, 3, None), "window");
        assert_eq!(area_of(&floats, 4, None), "window");
        assert_eq!(area_of(&floats, 4, Some("panel")), "window");
    }

    #[test]
    fn a_float_stays_in_its_lxapps_area() {
        assert_eq!(area_of(&[float(2)], 2, None), "content");
        assert_eq!(area_of(&[float(2)], 2, Some("panel")), "panel");
        let under_a_cover = [float(2), cover(3)];
        assert_eq!(area_of(&under_a_cover, 2, None), "content");
    }

    #[test]
    fn a_float_goes_back_to_its_lxapps_area_when_the_cover_closes() {
        assert_eq!(area_of(&[cover(3), float(4)], 4, None), "window");
        assert_eq!(area_of(&[float(4)], 4, None), "content");
    }

    #[test]
    fn everything_older_than_a_cover_is_behind_it() {
        let floats = [float(2), cover(3), float(4)];
        assert!(is_behind(&floats, HOST, HOST));
        assert!(is_behind(&floats, HOST, 2));
        assert!(!is_behind(&floats, HOST, 3));
        assert!(!is_behind(&floats, HOST, 4));
        assert!(!is_behind(&[float(2)], HOST, HOST));
    }

    #[test]
    fn a_dialog_open_before_a_cover_is_behind_it_and_a_later_one_is_not() {
        let (older, newer) = (8, 9);
        let floats = [Float {
            before: Some(older),
            ..cover(3)
        }];
        assert!(is_behind(&floats, HOST, older));
        assert!(!is_behind(&floats, HOST, newer));
    }

    #[test]
    fn the_last_opened_window_is_in_front() {
        assert_eq!(front(&[float(2), cover(3)]), Some(3));
        assert_eq!(front(&[cover(3), float(4)]), Some(4));
        assert_eq!(front(&[cover(3), float(4), cover(5)]), Some(5));
        assert_eq!(front(&[float(2)]), None);
    }

    #[test]
    fn escape_closes_the_float_in_front_that_a_press_beside_it_closes() {
        let closing = |float| Float {
            dismiss: true,
            ..float
        };
        assert_eq!(closed_by_escape(&[closing(float(2))]), Some(2));
        assert_eq!(closed_by_escape(&[cover(3), closing(cover(4))]), Some(4));
        assert_eq!(closed_by_escape(&[closing(float(2)), cover(3)]), None);
        let not_shown = waiting(cover(3));
        assert_eq!(closed_by_escape(&[closing(float(2)), not_shown]), Some(2));
        assert_eq!(closed_by_escape(&[]), None);
    }

    #[test]
    fn escape_closes_native_codes_document_and_no_other_float_that_stays() {
        let document = Float {
            document: true,
            ..float(4)
        };
        assert_eq!(closed_by_escape(&[cover(3), document]), Some(4));
        assert_eq!(closed_by_escape(&[document, float(5)]), None);
        assert_eq!(closed_by_escape(&[cover(3), float(4)]), None);
    }

    #[test]
    fn a_cover_not_shown_yet_is_in_nobodys_way() {
        let floats = [float(2), waiting(cover(3))];
        assert!(!is_covered(&floats));
        assert!(!is_behind(&floats, HOST, HOST));
        assert_eq!(front(&floats), None);
        assert_eq!(area_of(&floats, 3, None), "window");
        assert_eq!(after_closing(&floats, HOST, None), 2);
    }

    #[test]
    fn a_modal_float_over_a_cover_keeps_the_cover_out_of_reach() {
        let modal = |window| Float {
            modal: true,
            ..float(window)
        };
        let floats = [cover(3), modal(4)];
        assert!(is_behind(&floats, HOST, 3) && !is_behind(&floats, HOST, 4));
        assert!(!is_behind(&[cover(3), float(4)], HOST, 3));
        assert!(!is_behind(&[cover(3), waiting(modal(4))], HOST, 3));
        let older = [modal(2), cover(3)];
        assert!(is_behind(&older, HOST, 2) && !is_behind(&older, HOST, 3));
        assert!(!is_behind(&[modal(2)], HOST, HOST), "the shell stays live");
    }

    #[test]
    fn a_float_that_opens_in_front_gives_its_page_the_keyboard() {
        let (window, field, other_program) = (2, 7, 99);
        assert!(page_takes_keyboard(window, window, Some(window)));
        assert!(page_takes_keyboard(window, window, None));
        assert!(!page_takes_keyboard(window, window, Some(field)));
        assert!(!page_takes_keyboard(window, HOST, Some(HOST)));
        assert!(!page_takes_keyboard(window, other_program, None));
    }

    #[test]
    fn the_keyboard_goes_back_to_who_had_it() {
        let dialog = 9;
        assert_eq!(after_closing(&[], HOST, Some(HOST)), HOST);
        assert_eq!(after_closing(&[float(2)], HOST, Some(2)), 2);
        assert_eq!(after_closing(&[float(2)], HOST, Some(HOST)), HOST);
        assert_eq!(after_closing(&[], HOST, Some(dialog)), dialog);
        assert_eq!(after_closing(&[float(2)], HOST, None), 2);
        assert_eq!(after_closing(&[], HOST, None), HOST);
    }

    #[test]
    fn the_keyboard_never_goes_behind_a_cover_that_is_left() {
        assert_eq!(after_closing(&[cover(3)], HOST, Some(HOST)), 3);
        assert_eq!(after_closing(&[float(2), cover(3)], HOST, Some(2)), 3);
    }

    #[test]
    fn moving_or_sizing_a_window_over_the_host_moves_or_sizes_the_host() {
        let area = [100, 100, 900, 700];
        let moved = [130, 90, 930, 690];
        let snapped = [0, 0, 960, 1040];
        assert_eq!(moved_area(area, area, moved), moved);
        assert_eq!(moved_area(area, area, snapped), snapped);
        let (sheet, sheet_moved) = ([100, 400, 900, 700], [130, 390, 930, 690]);
        assert_eq!(moved_area(area, sheet, sheet_moved), moved);
        assert_eq!(moved_area(area, sheet, snapped), snapped);

        assert_eq!(host_for_area(area, area, snapped), snapped);
        let framed = [92, 70, 908, 708];
        assert_eq!(host_for_area(framed, area, moved), [122, 60, 938, 698]);
    }
}
