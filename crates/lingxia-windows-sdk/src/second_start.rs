//! A second start of the app, from the Start menu say: the app that runs comes forward, and the
//! second one ends. Two cannot share one data directory.

use std::path::Path;
use std::sync::atomic::Ordering;
use std::time::Duration;

use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_ABANDONED_0, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{
    CreateEventW, CreateMutexW, INFINITE, SetEvent, WaitForMultipleObjects, WaitForSingleObject,
};
use windows::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};
use windows::core::HSTRING;

/// How long a second start waits for the first to answer or to end.
const ANSWER_LIMIT: Duration = Duration::from_secs(5);
/// How often the first tries, while it has no window yet.
const RETRY: Duration = Duration::from_millis(50);

/// What the starts of one app share.
struct Meeting {
    /// Held by the start that runs, for as long as its process lives.
    running: Object,
    asked: Object,
    answered: Object,
}

struct Object(HANDLE);

// A kernel handle is good on every thread; the mutex is only taken on the one that starts.
unsafe impl Send for Object {}

impl Drop for Object {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

impl Meeting {
    fn at(place: &str) -> windows::core::Result<Self> {
        let name = |object: &str| HSTRING::from(format!("Local\\{place}.{object}"));
        unsafe {
            Ok(Self {
                running: Object(CreateMutexW(None, false, &name("running"))?),
                asked: Object(CreateEventW(None, false, false, &name("asked"))?),
                answered: Object(CreateEventW(None, false, false, &name("answered"))?),
            })
        }
    }

    fn is_first(&self) -> bool {
        let taken = unsafe { WaitForSingleObject(self.running.0, 0) };
        taken == WAIT_OBJECT_0 || taken == WAIT_ABANDONED_0
    }

    /// Whether the running app answered. One that ends meanwhile leaves its place to this start.
    fn is_answered(&self, limit: Duration) -> bool {
        unsafe {
            // This start is the user's, and may hand on the right to come forward.
            let _ = AllowSetForegroundWindow(ASFW_ANY);
            let _ = SetEvent(self.asked.0);
            WaitForMultipleObjects(
                &[self.answered.0, self.running.0],
                false,
                limit.as_millis() as u32,
            ) == WAIT_OBJECT_0
        }
    }

    /// Answers one ask once `come_forward` has a window. An app that is `ending` does not: the
    /// second start waits for its place.
    fn answer(&self, come_forward: impl Fn() -> bool, ending: impl Fn() -> bool) {
        if unsafe { WaitForSingleObject(self.asked.0, INFINITE) } != WAIT_OBJECT_0 {
            return std::thread::sleep(RETRY);
        }
        let tries = ANSWER_LIMIT.as_millis() / RETRY.as_millis();
        for _ in 0..tries {
            if ending() {
                return;
            }
            if come_forward() && !ending() {
                let _ = unsafe { SetEvent(self.answered.0) };
                return;
            }
            std::thread::sleep(RETRY);
        }
    }
}

/// Where the starts that share `data_dir`, which is of one app identity and one user, meet: its
/// path as the name of a kernel object, which may hold no backslash and has a limit. Each session
/// has its own such names.
fn place_of(data_dir: &Path) -> String {
    const LONGEST: usize = 200;
    let path = data_dir
        .to_string_lossy()
        .to_lowercase()
        .replace(['\\', '/'], "|");
    let skipped = path.chars().count().saturating_sub(LONGEST);
    format!("LingXia{}", path.chars().skip(skipped).collect::<String>())
}

/// Whether the app runs already and has come forward for this start, which is to end then.
/// Otherwise this start is the one that later ones ask. One a dev session made asks nobody.
pub(crate) fn is_taken_over(data_dir: &Path, come_forward: fn() -> bool) -> bool {
    let meeting = match Meeting::at(&place_of(data_dir)) {
        Ok(meeting) => meeting,
        Err(error) => {
            log::warn!("a second start of the app will not be noticed: {error}");
            return false;
        }
    };
    let driven = std::env::var_os("LINGXIA_DEV_WS_URL").is_some_and(|url| !url.is_empty());
    if !meeting.is_first() && !driven && meeting.is_answered(ANSWER_LIMIT) {
        return true;
    }
    let listening = std::thread::Builder::new()
        .name("lingxia-windows-second-start".into())
        .spawn(move || {
            loop {
                meeting.answer(come_forward, || crate::ENDING.load(Ordering::Acquire));
            }
        });
    if let Err(error) = listening {
        log::warn!("a second start of the app will not be noticed: {error}");
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meet(name: &str) -> Meeting {
        Meeting::at(&format!("LingXia-test-{}-{name}", std::process::id())).expect("meeting")
    }

    /// Runs `other` as another process would: a mutex belongs to a thread.
    fn elsewhere<T: Send + 'static>(other: impl FnOnce() -> T + Send + 'static) -> T {
        std::thread::spawn(other).join().expect("the other start")
    }

    #[test]
    fn a_second_start_ends_when_the_first_came_forward() {
        let first = meet("answered");
        assert!(first.is_first());
        let second = std::thread::spawn(|| {
            let second = meet("answered");
            (
                second.is_first(),
                second.is_answered(Duration::from_secs(5)),
            )
        });
        let mut tries = std::cell::Cell::new(0);
        first.answer(
            || {
                // No window at the first look.
                tries.set(tries.get() + 1);
                tries.get() > 1
            },
            || false,
        );
        assert_eq!(second.join().expect("the second start"), (false, true));
        assert_eq!(*tries.get_mut(), 2);
    }

    #[test]
    fn a_second_start_goes_on_when_the_first_does_not_answer() {
        let first = meet("silent");
        assert!(first.is_first());
        assert!(!elsewhere(
            || meet("silent").is_answered(Duration::from_millis(50))
        ));
    }

    #[test]
    fn a_first_that_is_ending_does_not_answer_with_the_window_it_still_has() {
        let first = meet("quitting");
        assert!(first.is_first());
        let second =
            std::thread::spawn(|| meet("quitting").is_answered(Duration::from_millis(500)));
        first.answer(|| true, || true);
        assert!(!second.join().expect("the second start"));
    }

    #[test]
    fn a_second_start_takes_the_place_of_a_first_that_ends() {
        assert!(elsewhere(|| {
            let first = meet("ending");
            let taken = first.is_first();
            // The thread ends with the mutex, as a process does.
            std::mem::forget(first);
            taken
        }));
        let second = meet("ending");
        assert!(!second.is_answered(Duration::from_secs(5)));
        assert!(second.is_first());
    }

    #[test]
    fn only_starts_of_one_app_for_one_user_meet() {
        let place = |path: &str| place_of(Path::new(path));
        let installed = place(r"C:\Users\Ann\AppData\Local\com.example.app\data");
        assert_eq!(
            installed,
            place(r"c:\users\ann\appdata\local\com.example.app\data")
        );
        for other in [
            r"C:\Users\Ann\AppData\Local\com.example.app.dev\data",
            r"C:\Users\Ben\AppData\Local\com.example.app\data",
        ] {
            assert_ne!(installed, place(other));
        }
        let long = format!(r"C:\{}\one\data", "deep\\".repeat(80));
        assert!(place(&long).len() < 250 && !place(&long).contains('\\'));
        assert_ne!(place(&long), place(&long.replace("one", "two")));
    }
}
