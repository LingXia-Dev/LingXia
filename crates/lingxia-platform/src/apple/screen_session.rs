//! The login session an automation run shares with the person at the Mac, and keeping its
//! display awake for the run. Public API only.

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};
use objc2_core_foundation::{CFBoolean, CFDictionary, CFString, CFType};
use objc2_foundation::NSString;
/// The key `CGSessionCopyCurrentDictionary` sets while the session's screen
/// is locked; absent otherwise.
const SCREEN_IS_LOCKED_KEY: &str = "CGSSessionScreenIsLocked";

/// Whether this process's login session has its screen locked, or `None`
/// when the process has no window-server session to ask about.
///
/// A locked session keeps running, but WebKit treats every page as hidden:
/// animation frames stop and sheets never slide in.
pub fn screen_locked() -> Option<bool> {
    let session = objc2_core_graphics::CGSessionCopyCurrentDictionary()?;
    Some(screen_locked_in(&session))
}

fn screen_locked_in(session: &CFDictionary) -> bool {
    // SAFETY: the session dictionary's keys are strings and its values are
    // CoreFoundation objects; the value is type-checked before use.
    let session: &CFDictionary<CFString, CFType> = unsafe { session.cast_unchecked() };
    session
        .get(&CFString::from_static_str(SCREEN_IS_LOCKED_KEY))
        .and_then(|value| value.downcast::<CFBoolean>().ok())
        .is_some_and(|locked| locked.as_bool())
}

/// A user-activity assertion: it wakes a display that is already asleep, as
/// someone touching the keyboard would, and is released when it drops.
/// Keeping an awake display awake is the display-sleep activity's job.
struct UserActivity(objc2_io_kit::IOPMAssertionID);

impl Drop for UserActivity {
    fn drop(&mut self) {
        objc2_io_kit::IOPMAssertionRelease(self.0);
    }
}

fn declare_user_activity(reason: &str) -> Option<UserActivity> {
    const IO_RETURN_SUCCESS: objc2_io_kit::IOReturn = 0;
    let name = CFString::from_str(reason);
    let mut id: objc2_io_kit::IOPMAssertionID = 0;
    // SAFETY: `name` is a live CFString and `id` a valid out pointer.
    let status = unsafe {
        objc2_io_kit::IOPMAssertionDeclareUserActivity(
            Some(&name),
            objc2_io_kit::IOPMUserActiveType::Local,
            &mut id,
        )
    };
    (status == IO_RETURN_SUCCESS).then_some(UserActivity(id))
}

/// An `NSProcessInfo` activity that keeps the display (and the system) from
/// idle sleep until it drops.
struct DisplayAwakeActivity(Retained<AnyObject>);

// The token is only passed back to `-[NSProcessInfo endActivity:]`, which is
// thread-safe.
unsafe impl Send for DisplayAwakeActivity {}
unsafe impl Sync for DisplayAwakeActivity {}

impl Drop for DisplayAwakeActivity {
    fn drop(&mut self) {
        unsafe {
            let info: *mut AnyObject = msg_send![class!(NSProcessInfo), processInfo];
            if !info.is_null() {
                let _: () = msg_send![info, endActivity: &*self.0];
            }
        }
    }
}

fn begin_display_awake_activity(reason: &str) -> Option<DisplayAwakeActivity> {
    // NSActivityIdleDisplaySleepDisabled | NSActivityUserInitiated
    const NS_ACTIVITY_IDLE_DISPLAY_SLEEP_DISABLED: u64 = 1 << 40;
    const NS_ACTIVITY_USER_INITIATED: u64 = 0x00FF_FFFF;
    objc2::rc::autoreleasepool(|_| unsafe {
        let info: *mut AnyObject = msg_send![class!(NSProcessInfo), processInfo];
        if info.is_null() {
            return None;
        }
        let reason = NSString::from_str(reason);
        let activity: *mut AnyObject = msg_send![
            info,
            beginActivityWithOptions: NS_ACTIVITY_IDLE_DISPLAY_SLEEP_DISABLED
                | NS_ACTIVITY_USER_INITIATED,
            reason: &*reason
        ];
        Retained::retain(activity).map(DisplayAwakeActivity)
    })
}

/// Wakes the display and keeps it awake while it lives. An automation run
/// holds one: WebKit stops animation frames for a page whose display is
/// asleep, so rAF- and transition-driven UI would never move under a spec.
pub struct DisplayAwake {
    _activity: DisplayAwakeActivity,
    _user_activity: Option<UserActivity>,
}

/// Public API only: a user-activity assertion (`IOPMAssertionDeclareUserActivity`)
/// wakes a display that is already asleep -- the display-sleep activity alone
/// only keeps an awake one awake -- and an `NSProcessInfo` activity with
/// `NSActivityIdleDisplaySleepDisabled` keeps it on; both end when the guard
/// drops. Neither unlocks a locked screen, and neither helps a page in a
/// fully covered window: WebKit pauses its animation frames and nothing
/// public changes that.
pub fn keep_display_awake(reason: &str) -> Option<DisplayAwake> {
    let user_activity = declare_user_activity(reason);
    begin_display_awake_activity(reason).map(|activity| DisplayAwake {
        _activity: activity,
        _user_activity: user_activity,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(
        entries: &[(&'static str, &CFType)],
    ) -> objc2_core_foundation::CFRetained<CFDictionary> {
        let keys: Vec<_> = entries
            .iter()
            .map(|(key, _)| CFString::from_static_str(key))
            .collect();
        let key_refs: Vec<&CFString> = keys.iter().map(|key| &**key).collect();
        let values: Vec<&CFType> = entries.iter().map(|(_, value)| *value).collect();
        let typed = CFDictionary::<CFString, CFType>::from_slices(&key_refs, &values);
        // SAFETY: an untyped view of the same dictionary.
        unsafe { objc2_core_foundation::CFRetained::cast_unchecked(typed) }
    }

    #[test]
    fn a_session_says_locked_only_through_its_lock_key() {
        let locked = session(&[(SCREEN_IS_LOCKED_KEY, &**CFBoolean::new(true))]);
        assert!(screen_locked_in(&locked));

        let unlocked = session(&[(SCREEN_IS_LOCKED_KEY, &**CFBoolean::new(false))]);
        assert!(!screen_locked_in(&unlocked));

        // The key is absent while the screen is unlocked.
        let absent = session(&[("kCGSSessionOnConsoleKey", &**CFBoolean::new(true))]);
        assert!(!screen_locked_in(&absent));
    }

    #[test]
    fn a_lock_key_of_another_type_is_not_a_lock() {
        let odd = CFString::from_static_str("yes");
        let odd = session(&[(SCREEN_IS_LOCKED_KEY, &**odd)]);
        assert!(!screen_locked_in(&odd));
    }
}
