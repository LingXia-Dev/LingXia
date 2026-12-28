use lxapp::LxAppDelegate;

#[derive(Debug, PartialEq, Eq)]
#[repr(i32)]
pub(crate) enum Close {
    Stale = 0,
    Accepted = 1,
    Gone = 2,
}

impl Close {
    fn for_session(reported: i64, current: Option<u64>) -> Self {
        if reported <= 0 {
            return Self::Stale;
        }
        match current {
            None => Self::Gone,
            Some(id) if id == reported as u64 => Self::Accepted,
            Some(_) => Self::Stale,
        }
    }
}

pub(crate) fn report(appid: &str, session_id: i64) -> Close {
    let app = lxapp::try_get(appid);
    let result = Close::for_session(session_id, app.as_ref().map(|app| app.session_id()));
    if let (Close::Accepted, Some(app)) = (&result, app) {
        app.on_lxapp_closed(session_id as u64);
    }
    result
}

#[test]
fn a_late_close_can_clear_the_old_pane_but_never_its_replacement() {
    assert_eq!(Close::for_session(7, Some(7)), Close::Accepted);
    assert_eq!(report("absent-close-test", 7), Close::Gone);
    assert_eq!(Close::for_session(7, Some(8)), Close::Stale);
    for invalid in [0, -1] {
        assert_eq!(report("absent-close-test", invalid), Close::Stale);
    }
}
